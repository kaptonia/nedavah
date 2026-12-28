// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

interface IERC20 { function transferFrom(address from, address to, uint256 value) external returns (bool); }
interface IERC1271 { function isValidSignature(bytes32 digest, bytes calldata signature) external view returns (bytes4); }

/// A reader's monthly support for an author. The reader signs the terms once; from then on the
/// address named in them may move the agreed amount from the reader to the author, straight from
/// wallet to wallet, at most once in a calendar month (UTC) until the last month agreed.
///
/// What nobody can do, whoever holds the trigger's key: take more, pay anyone else, take twice in
/// a month, take for a month gone by, go on past the end or after the reader has cancelled. There
/// is no owner, no upgrade and no way to change terms, and the contract never holds a coin.
///
/// The trigger decides one thing: whether a month is taken at all. It is somebody the reader can
/// name, because it knows what this contract cannot: that the author has a new address, or has
/// said that this month is enough.
contract Monthly {
    struct Terms {
        address payer;
        address to;
        uint96 amount;
        uint8 months;
        address trigger;
        /// Any number not used with the same terms before.
        uint256 salt;
        /// The terms can be opened until this moment.
        uint256 deadline;
    }

    /// Two words. `last` and `end` count months from year 0; `end` is 0 once cancelled.
    struct Plan {
        address payer;
        uint96 amount;
        address to;
        uint24 last;
        uint24 end;
        uint40 at;
    }

    IERC20 public immutable token;
    mapping(bytes32 id => Plan) public plans;
    mapping(bytes32 id => address) public triggers;

    /// The longest a reader can agree to at once.
    uint8 public constant MOST_MONTHS = 12;
    /// Two months meet at midnight; this keeps their payments apart.
    uint256 public constant APART = 21 days;

    bytes32 public constant TERMS =
        keccak256("Terms(address payer,address to,uint96 amount,uint8 months,address trigger,uint256 salt,uint256 deadline)");
    bytes32 public constant CANCEL = keccak256("Cancel(bytes32 id)");
    bytes32 private constant DOMAIN = keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)");

    event Opened(bytes32 indexed id, address indexed payer, address indexed to, uint96 amount, uint24 first, uint24 end, address trigger);
    event Charged(bytes32 indexed id, uint24 month);
    event Cancelled(bytes32 indexed id);

    error BadTerms();
    error Late();
    error Used();
    error NotAllowed();
    error NotNow();
    error Signature();
    error Unpaid();

    constructor(IERC20 token_) { token = token_; }

    /// The months of year 0 to the month `time` falls in, by the proleptic Gregorian calendar.
    function monthOf(uint256 time) public pure returns (uint24) {
        unchecked {
            // Days from 1 March of year 0, in eras of 400 years, so that a leap day ends a year.
            uint256 z = time / 1 days + 719468;
            uint256 doe = z % 146097;
            uint256 yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
            uint256 mp = (5 * (doe - (365 * yoe + yoe / 4 - yoe / 100)) + 2) / 153;
            return uint24((yoe + z / 146097 * 400) * 12 + mp + 2);
        }
    }

    function separator() public view returns (bytes32) {
        return keccak256(abi.encode(DOMAIN, keccak256("nedavah monthly"), keccak256("1"), block.chainid, address(this)));
    }

    /// The name of a plan: the struct hash of its terms.
    function idOf(Terms calldata t) public pure returns (bytes32) { return keccak256(abi.encode(TERMS, t)); }

    /// Opens a plan and takes the first month. Sent by the reader, or by the trigger with the
    /// reader's signature.
    function open(Terms calldata t, bytes calldata signature) external returns (bytes32 id) {
        if (t.to == address(0) || t.to == t.payer || t.amount == 0 || t.months == 0 || t.months > MOST_MONTHS || t.trigger == address(0)) revert BadTerms();
        if (block.timestamp > t.deadline) revert Late();
        id = idOf(t);
        if (msg.sender != t.payer) {
            if (msg.sender != t.trigger) revert NotAllowed();
            _signed(t.payer, id, signature);
        }
        if (plans[id].payer != address(0)) revert Used();
        uint24 m = monthOf(block.timestamp);
        uint24 end = m + t.months - 1;
        plans[id] = Plan(t.payer, t.amount, t.to, m, end, uint40(block.timestamp));
        triggers[id] = t.trigger;
        emit Opened(id, t.payer, t.to, t.amount, m, end, t.trigger);
        _pay(id, t.payer, t.to, t.amount, m);
    }

    /// Takes this month. A month that is not taken while it lasts is never taken.
    function charge(bytes32 id) external {
        if (msg.sender != triggers[id]) revert NotAllowed();
        Plan storage p = plans[id];
        uint24 m = monthOf(block.timestamp);
        if (m <= p.last || m > p.end || block.timestamp < p.at + APART) revert NotNow();
        p.last = m;
        p.at = uint40(block.timestamp);
        _pay(id, p.payer, p.to, p.amount, m);
    }

    /// Ends a plan for good. Sent by the reader, or by anybody with the reader's signature.
    function cancel(bytes32 id, bytes calldata signature) external {
        Plan storage p = plans[id];
        address payer = p.payer;
        if (payer == address(0)) revert NotAllowed();
        if (msg.sender != payer) _signed(payer, keccak256(abi.encode(CANCEL, id)), signature);
        if (p.end == 0) return;
        p.end = 0;
        emit Cancelled(id);
    }

    function _pay(bytes32 id, address from, address to, uint256 amount, uint24 month) private {
        emit Charged(id, month);
        if (!token.transferFrom(from, to, amount)) revert Unpaid();
    }

    /// An ordinary key's signature, or a contract wallet's own word. A key that also carries code
    /// signs as a key first.
    function _signed(address who, bytes32 what, bytes calldata signature) private view {
        bytes32 digest = keccak256(abi.encodePacked("\x19\x01", separator(), what));
        if (signature.length == 65) {
            (bytes32 r, bytes32 s) = abi.decode(signature, (bytes32, bytes32));
            uint8 v = uint8(signature[64]);
            if (uint256(s) <= 0x7FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF5D576E7357A4501DDFE92F46681B20A0 && (v == 27 || v == 28) && ecrecover(digest, v, r, s) == who) return;
        }
        if (who.code.length > 0) {
            (bool ok, bytes memory out) = who.staticcall(abi.encodeCall(IERC1271.isValidSignature, (digest, signature)));
            if (ok && out.length >= 32 && bytes32(out) == bytes32(IERC1271.isValidSignature.selector)) return;
        }
        revert Signature();
    }
}
