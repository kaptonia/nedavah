// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

interface IERC20 { function transferFrom(address from, address to, uint256 value) external returns (bool); }
interface IPermit { function permit(address owner, address spender, uint256 value, uint256 deadline, uint8 v, bytes32 r, bytes32 s) external; }

/// A reader's monthly support for an author. The reader opens a plan and pays the first month;
/// from then on the author may come for the agreed amount, straight from the reader's wallet to
/// the author's, at most once in a calendar month (UTC) until the last month agreed.
///
/// Two people have a part in a plan and nobody else: the reader, who can end it at any moment,
/// and the author, who can take a month, let it go by, or end it. The author cannot take more,
/// nor twice in a month, nor for a month gone by, nor after the end. There is no owner, no
/// upgrade and no way to change a plan, and the contract never holds a coin.
contract Monthly {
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

    /// The longest a reader can agree to at once.
    uint8 public constant MOST_MONTHS = 12;
    /// Two months meet at midnight; this keeps their payments apart.
    uint256 public constant APART = 21 days;

    event Opened(bytes32 indexed id, address indexed payer, address indexed to, uint96 amount, uint24 first, uint24 end);
    /// Follows the token's own Transfer of the same payment.
    event Charged(bytes32 indexed id, uint24 month);
    /// The author came, and the reader's wallet had too little or no longer allows it.
    event Missed(bytes32 indexed id, uint24 month);
    event Cancelled(bytes32 indexed id, address by);

    error BadTerms();
    error Used();
    error NotAllowed();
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

    /// The name of a plan. The reader is part of it, so nobody can take a name before them.
    function idOf(address payer, bytes32 salt) public pure returns (bytes32) { return keccak256(abi.encode(payer, salt)); }

    /// Opens a plan of the caller's and pays the first month.
    function open(bytes32 salt, address to, uint96 amount, uint8 months) public returns (bytes32 id) {
        if (to == address(0) || to == msg.sender || amount == 0 || months == 0 || months > MOST_MONTHS) revert BadTerms();
        id = idOf(msg.sender, salt);
        if (plans[id].payer != address(0)) revert Used();
        uint24 m = monthOf(block.timestamp);
        uint24 end = m + months - 1;
        plans[id] = Plan(msg.sender, amount, to, m, end, uint40(block.timestamp));
        emit Opened(id, msg.sender, to, amount, m, end);
        if (!token.transferFrom(msg.sender, to, amount)) revert Unpaid();
        emit Charged(id, m);
    }

    /// The same, with the reader's signed permission for the coming months. Somebody may have
    /// handed that permission to the token already; what counts is whether the payment goes through.
    function openWithPermit(bytes32 salt, address to, uint96 amount, uint8 months, uint256 value, uint256 deadline, uint8 v, bytes32 r, bytes32 s) external returns (bytes32) {
        try IPermit(address(token)).permit(msg.sender, address(this), value, deadline, v, r, s) {} catch {}
        return open(salt, to, amount, months);
    }

    /// The author takes this month from as many readers as are named. One whose month is not due,
    /// or whose plan has ended, is passed over; one who cannot pay is marked, and can be tried
    /// again while the month lasts. A month that is not taken while it lasts is never taken.
    function charge(bytes32[] calldata ids) external returns (uint256 taken) {
        uint24 m = monthOf(block.timestamp);
        for (uint256 i; i < ids.length; i++) {
            bytes32 id = ids[i];
            Plan storage p = plans[id];
            if (p.to != msg.sender) revert NotAllowed();
            (uint24 last, uint40 at) = (p.last, p.at);
            if (m <= last || m > p.end || block.timestamp < at + APART) continue;
            p.last = m;
            p.at = uint40(block.timestamp);
            uint96 amount = p.amount;
            if (_moved(p.payer, msg.sender, amount)) {
                taken += amount;
                emit Charged(id, m);
            } else {
                p.last = last;
                p.at = at;
                emit Missed(id, m);
            }
        }
    }

    /// Ends plans for good. Each by its reader or by its author.
    function cancel(bytes32[] calldata ids) external {
        for (uint256 i; i < ids.length; i++) {
            Plan storage p = plans[ids[i]];
            if (msg.sender != p.payer && msg.sender != p.to) revert NotAllowed();
            if (p.end == 0) continue;
            p.end = 0;
            emit Cancelled(ids[i], msg.sender);
        }
    }

    function _moved(address from, address to, uint256 amount) private returns (bool) {
        try token.transferFrom(from, to, amount) returns (bool ok) { return ok; } catch { return false; }
    }
}
