// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

interface IERC20 { function transferFrom(address from, address to, uint256 value) external returns (bool); }
interface IPermit { function permit(address owner, address spender, uint256 value, uint256 deadline, uint8 v, bytes32 r, bytes32 s) external; }

/// What a plan paid to a company asks of it (CHELEK, the company contract standard): the ledger
/// money comes in at names its company, and the company says who holds a seat and who manages.
interface ILedger { function company() external view returns (address); }
interface ICompany {
    function holds(address who) external view returns (bool);
    function managerOf(address who) external view returns (bool active, uint32 epoch, string[] memory tags);
}

/// A reader's monthly support for an author. The reader opens a plan and pays the first month;
/// from then on the author may come for the agreed amount, straight from the reader's wallet to
/// the author's, at most once in a calendar month (UTC) until the last month agreed.
///
/// Two parties have a part in a plan and nobody else: the reader, who can end it at any moment,
/// and the author, who can take a month, let it go by, or end it. The author cannot take more,
/// nor twice in a month, nor for a month gone by, nor after the end. There is no owner, no
/// upgrade and no way to change a plan, and the contract never holds a coin.
///
/// The author may be a company: `to` is then its ledger, which cannot come by itself. Whoever
/// holds a seat or manages there at that moment may come in its stead, and what they take goes
/// to the ledger and nowhere else. Ending plans cannot be undone, so that is for the company's
/// own address, which calls a function here by a passed proposal and in no other way.
contract Monthly {
    /// Two words. `last` and `end` count months from year 0; `end` is 0 once cancelled. `round` is
    /// the round of `to` the plan was opened in: a plan whose round is behind `rounds(to)` is over,
    /// whatever its `end` says.
    struct Plan {
        address payer;
        uint96 amount;
        address to;
        uint24 last;
        uint24 end;
        uint40 at;
        uint8 round;
    }

    IERC20 public immutable token;
    mapping(bytes32 id => Plan) public plans;
    /// How often all plans of a payee have been ended at once. Those of an earlier round are over.
    mapping(address to => uint8) public rounds;

    /// The longest a reader can agree to at once.
    uint8 public constant MOST_MONTHS = 12;
    /// Two months meet at midnight; this keeps their payments apart.
    uint256 public constant APART = 21 days;

    event Opened(bytes32 indexed id, address indexed payer, address indexed to, uint96 amount, uint24 first, uint24 end);
    /// Follows the token's own Transfer of the same payment.
    event Charged(bytes32 indexed id, uint24 month);
    /// The author came and the payment did not go through: the reader's wallet had too little or no
    /// longer allows it, or the coin refused it for a reason of its own. The plan is as it was, and
    /// the month can be tried again while it lasts.
    event Missed(bytes32 indexed id, uint24 month);
    event Cancelled(bytes32 indexed id, address by);
    /// Every plan opened for `to` until now has ended.
    event AllCancelled(address indexed to, address by);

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

    /// Opens a plan of the caller's and pays the first month. The payee is never this contract: no
    /// entry of it takes a coin in.
    function open(bytes32 salt, address to, uint96 amount, uint8 months) public returns (bytes32 id) {
        if (to == address(0) || to == address(this) || to == msg.sender || amount == 0 || months == 0 || months > MOST_MONTHS) revert BadTerms();
        id = idOf(msg.sender, salt);
        if (plans[id].payer != address(0)) revert Used();
        uint24 m = monthOf(block.timestamp);
        uint24 end = m + months - 1;
        plans[id] = Plan(msg.sender, amount, to, m, end, uint40(block.timestamp), rounds[to]);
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

    /// The author, or somebody of the company, takes this month from as many readers as are named. One whose month is not due,
    /// or whose plan has ended, is passed over; one who cannot pay is marked, and can be tried
    /// again while the month lasts. A month that is not taken while it lasts is never taken.
    /// A plan that is not theirs to take, or was never opened, undoes the whole list.
    function charge(bytes32[] calldata ids) external returns (uint256 taken) {
        uint24 m = monthOf(block.timestamp);
        address known;
        for (uint256 i; i < ids.length; i++) {
            bytes32 id = ids[i];
            Plan storage p = plans[id];
            address to = p.to;
            if (to != known || to == address(0)) {
                if (!_comesFor(to, msg.sender)) revert NotAllowed();
                known = to;
            }
            (uint24 last, uint40 at) = (p.last, p.at);
            if (m <= last || m > p.end || block.timestamp < at + APART || p.round != rounds[to]) continue;
            p.last = m;
            p.at = uint40(block.timestamp);
            uint96 amount = p.amount;
            if (_moved(p.payer, to, amount)) {
                taken += amount;
                emit Charged(id, m);
            } else {
                p.last = last;
                p.at = at;
                emit Missed(id, m);
            }
        }
    }

    /// Ends plans for good. Each by its reader, or by its author, or by the company itself.
    /// One that is not theirs to end, or was never opened, undoes the whole list.
    function cancel(bytes32[] calldata ids) external {
        for (uint256 i; i < ids.length; i++) {
            Plan storage p = plans[ids[i]];
            if (msg.sender != p.payer && !_endsFor(p.to, msg.sender)) revert NotAllowed();
            if (p.end == 0) continue;
            p.end = 0;
            emit Cancelled(ids[i], msg.sender);
        }
    }

    /// Ends every plan opened for `to` until now, however many there are and whoever opened one
    /// while this was being decided. Plans opened afterwards are new ones.
    function cancelAll(address to) external {
        if (!_endsFor(to, msg.sender)) revert NotAllowed();
        rounds[to]++;
        emit AllCancelled(to, msg.sender);
    }

    /// Whether `who` may take a month for `to`.
    function _comesFor(address to, address who) private view returns (bool) {
        if (who == to) return true;
        address c = _companyOf(to);
        return c != address(0) && (_yes(c, abi.encodeCall(ICompany.holds, (who)), 32) || _yes(c, abi.encodeCall(ICompany.managerOf, (who)), 128));
    }

    /// Whether `who` may end plans for `to`.
    function _endsFor(address to, address who) private view returns (bool) {
        if (who == to) return true;
        address c = _companyOf(to);
        return c != address(0) && who == c;
    }

    /// The company a ledger belongs to; zero where `to` names no company.
    function _companyOf(address to) private view returns (address) {
        if (to.code.length == 0) return address(0);
        (bool ok, bytes memory out) = to.staticcall(abi.encodeCall(ILedger.company, ()));
        if (!ok || out.length != 32) return address(0);
        uint256 a = abi.decode(out, (uint256));
        return a > type(uint160).max ? address(0) : address(uint160(a));
    }

    /// Whether the first word answered is exactly true.
    function _yes(address c, bytes memory ask, uint256 least) private view returns (bool) {
        (bool ok, bytes memory out) = c.staticcall(ask);
        if (!ok || out.length < least) return false;
        uint256 first;
        assembly { first := mload(add(out, 32)) }
        return first == 1;
    }

    function _moved(address from, address to, uint256 amount) private returns (bool) {
        try token.transferFrom(from, to, amount) returns (bool ok) { return ok; } catch { return false; }
    }
}
