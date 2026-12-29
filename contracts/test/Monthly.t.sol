// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test, Vm} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";

contract Coin {
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;
    mapping(address => uint256) public nonces;
    uint8 public mode;
    event Transfer(address indexed from, address indexed to, uint256 value);
    function set(uint8 m) external { mode = m; }
    function mint(address a, uint256 v) external { balanceOf[a] += v; }
    function approve(address s, uint256 v) external returns (bool) { allowance[msg.sender][s] = v; return true; }
    function digest(address o, address s, uint256 v, uint256 d) public view returns (bytes32) { return keccak256(abi.encode(o, s, v, nonces[o], d, address(this), block.chainid)); }
    function permit(address o, address s, uint256 v, uint256 d, uint8 vv, bytes32 r, bytes32 ss) external { require(block.timestamp <= d && ecrecover(digest(o, s, v, d), vv, r, ss) == o && o != address(0), "permit"); nonces[o]++; allowance[o][s] = v; }
    function transferFrom(address f, address t, uint256 v) external returns (bool) {
        if (mode == 1) return false;
        allowance[f][msg.sender] -= v; balanceOf[f] -= v; balanceOf[t] += v; emit Transfer(f, t, v); return true;
    }
}
/// Tries to come back in while it is being paid from.
contract Thief {
    Monthly m; bytes32[] ids; uint256 public got; address author;
    function aim(Monthly m_, bytes32 id) external { m = m_; ids.push(id); }
    function go() external returns (uint256) { return m.charge(ids); }
    function transferFrom(address, address, uint256) external returns (bool) { if (address(m) != address(0)) try m.charge(ids) returns (uint256 x) { got += x; } catch {} return true; }
}

/// A ledger and its company, as far as they are asked.
contract Company {
    mapping(address => bool) public holds; mapping(address => bool) managers; Ledger public ledger;
    constructor() { ledger = new Ledger(); }
    function seat(address a, bool on) external { holds[a] = on; }
    function manage(address a, bool on) external { managers[a] = on; }
    function managerOf(address a) external view returns (bool, uint32, string[] memory) { string[] memory t = new string[](1); t[0] = "nedavah"; return (managers[a], 1, t); }
    function act(address to, bytes calldata d) external { (bool ok, bytes memory r) = to.call(d); if (!ok) assembly { revert(add(r, 32), mload(r)) } }
}
contract Ledger { address public immutable company = msg.sender; }
/// Contracts that answer a question about a company with something else.
contract Odd {
    uint256 immutable kind; constructor(uint256 k) { kind = k; }
    fallback() external { uint256 k = kind; assembly { switch k case 0 { return(0, 0) } case 1 { mstore(0, not(0)) return(0, 32) } case 2 { mstore(0, 2) return(0, 32) } case 3 { mstore(0, address()) return(0, 32) } case 4 { mstore(0, 1) return(0, 31) } case 5 { invalid() } default { mstore(0, caller()) return(0, 64) } } }
}

contract MonthlyTest is Test {
    Coin c; Monthly m;
    uint256 constant PK = 0xA11CE; address reader; address to = address(0xB0B);
    uint256 constant T0 = 1798434000; // 2026-12-28
    function setUp() public { vm.warp(T0); c = new Coin(); m = new Monthly(IERC20(address(c))); reader = vm.addr(PK); ready(reader); }
    function ready(address a) internal { c.mint(a, 1e12); vm.prank(a); c.approve(address(m), type(uint256).max); }
    function start(address who, uint256 salt, uint96 a, uint8 n) internal returns (bytes32) { vm.prank(who); return m.open(bytes32(salt), to, a, n); }
    function start(uint96 a, uint8 n) internal returns (bytes32) { return start(reader, 1, a, n); }
    function one(bytes32 id) internal pure returns (bytes32[] memory l) { l = new bytes32[](1); l[0] = id; }
    function take(bytes32 id) internal returns (uint256) { vm.prank(to); return m.charge(one(id)); }
    function end(bytes32 id) internal view returns (uint24 e) { (,,,, e,,) = m.plans(id); }
    function last(bytes32 id) internal view returns (uint24 l) { (,,, l,,,) = m.plans(id); }
    function civil(uint256 y, uint256 mo, uint256 d) internal pure returns (uint256) { unchecked { uint256 yy = mo <= 2 ? y - 1 : y; uint256 yoe = yy % 400; uint256 doy = (153 * (mo > 2 ? mo - 3 : mo + 9) + 2) / 5 + d - 1; return (yy / 400 * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468) * 1 days; } }

    // ---- the calendar

    /// Every day from 1970 to 2170 against a calendar counted by hand.
    function test_every_day_of_two_centuries() public view {
        uint8[12] memory len = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        uint256 day;
        for (uint256 y = 1970; y < 2170; y++) for (uint256 k; k < 12; k++) {
            uint256 n = len[k] + (k == 1 && (y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)) ? 1 : 0);
            for (uint256 d; d < n; d++) { if (d == 0 || d == n - 1) { assertEq(m.monthOf(day * 1 days), y * 12 + k); assertEq(m.monthOf(day * 1 days + 86399), y * 12 + k); } day++; }
        }
    }
    function testFuzz_month_never_goes_back(uint40 a, uint32 b) public view { uint24 x = m.monthOf(a); uint24 y = m.monthOf(uint256(a) + b); assertGe(y, x); assertLe(y - x, uint256(b) / 28 days + 1); }

    // ---- opening

    function test_open_takes_the_first_month_wallet_to_wallet() public { bytes32 id = start(5e6, 12); assertEq(id, m.idOf(reader, bytes32(uint256(1)))); assertEq(c.balanceOf(to), 5e6); assertEq(c.balanceOf(address(m)), 0); (address p, uint96 a, address t, uint24 l, uint24 e, uint40 at, uint8 round) = m.plans(id); assertEq(p, reader); assertEq(a, 5e6); assertEq(t, to); assertEq(l, 2026 * 12 + 11); assertEq(e, l + 11); assertEq(at, T0); assertEq(round, 0); }
    function test_a_plan_opens_once_even_after_cancelling() public { bytes32 id = start(5e6, 3); vm.prank(reader); vm.expectRevert(Monthly.Used.selector); m.open(bytes32(uint256(1)), to, 5e6, 3); vm.prank(reader); m.cancel(one(id)); vm.prank(reader); vm.expectRevert(Monthly.Used.selector); m.open(bytes32(uint256(1)), to, 5e6, 3); }
    function test_nobody_takes_a_name_before_the_reader(address x) public { vm.assume(x != reader && x != to && x != address(0) && x != address(m) && x != address(c)); ready(x); start(x, 1, 1, 12); bytes32 id = start(5e6, 3); assertEq(id, m.idOf(reader, bytes32(uint256(1)))); assertEq(last(id), 2026 * 12 + 11); }
    function test_bad_terms() public { address[5] memory t = [address(0), reader, to, to, to]; uint96[5] memory a = [uint96(1), 1, 0, 1, 1]; uint8[5] memory n = [3, 3, 3, 0, 13]; for (uint256 i; i < 5; i++) { vm.prank(reader); vm.expectRevert(Monthly.BadTerms.selector); m.open(0, t[i], a[i], n[i]); } }
    function test_an_unpaid_first_month_opens_nothing() public { vm.prank(reader); c.approve(address(m), 0); vm.prank(reader); vm.expectRevert(); m.open(0, to, 5e6, 3); c.set(1); vm.prank(reader); vm.expectRevert(Monthly.Unpaid.selector); m.open(0, to, 5e6, 3); (address p,,,,,,) = m.plans(m.idOf(reader, 0)); assertEq(p, address(0)); }
    function permitted(uint256 value, uint256 until) internal returns (uint8 v, bytes32 r, bytes32 s) { vm.prank(reader); c.approve(address(m), 0); return vm.sign(PK, c.digest(reader, address(m), value, until)); }
    function test_open_with_a_signed_permission() public { (uint8 v, bytes32 r, bytes32 s) = permitted(60e6, T0 + 1); vm.prank(reader); bytes32 id = m.openWithPermit(0, to, 5e6, 12, 60e6, T0 + 1, v, r, s); assertEq(c.allowance(reader, address(m)), 55e6); vm.warp(civil(2027, 1, 25)); assertEq(take(id), 5e6); }
    /// Whoever hands the permission in first stops nothing.
    function test_a_permission_already_handed_in() public { (uint8 v, bytes32 r, bytes32 s) = permitted(60e6, T0 + 1); vm.prank(address(0xBAD)); c.permit(reader, address(m), 60e6, T0 + 1, v, r, s); vm.prank(reader); m.openWithPermit(0, to, 5e6, 12, 60e6, T0 + 1, v, r, s); assertEq(c.balanceOf(to), 5e6); }
    function test_a_bad_permission_opens_nothing() public { (uint8 v, bytes32 r, bytes32 s) = permitted(60e6, T0 + 1); vm.prank(reader); vm.expectRevert(); m.openWithPermit(0, to, 5e6, 12, 61e6, T0 + 1, v, r, s); }

    // ---- taking a month

    function test_a_year() public {
        bytes32 id = start(5e6, 12);
        for (uint256 k = 1; k <= 11; k++) { vm.warp(civil(2027, k, 25) + 3 hours); assertEq(take(id), 5e6); assertEq(c.balanceOf(to), 5e6 * (k + 1)); assertEq(take(id), 0); assertEq(c.balanceOf(to), 5e6 * (k + 1)); }
        vm.warp(civil(2027, 12, 25)); assertEq(take(id), 0); assertEq(c.balanceOf(to), 60e6);
    }
    function test_only_the_author(address x) public { bytes32 id = start(5e6, 12); vm.assume(x != to); vm.warp(T0 + 30 days); vm.prank(x); vm.expectRevert(Monthly.NotAllowed.selector); m.charge(one(id)); assertEq(c.balanceOf(to), 5e6); }
    function test_an_unknown_plan(bytes32 id) public { vm.prank(to); vm.expectRevert(Monthly.NotAllowed.selector); m.charge(one(id)); vm.prank(reader); vm.expectRevert(Monthly.NotAllowed.selector); m.cancel(one(id)); }
    function test_a_missed_month_is_gone() public { bytes32 id = start(5e6, 4); vm.warp(civil(2027, 3, 20)); assertEq(take(id), 5e6); assertEq(c.balanceOf(to), 10e6); vm.warp(civil(2027, 3, 31)); assertEq(take(id), 0); vm.warp(civil(2027, 4, 25)); assertEq(take(id), 0); }
    function test_two_months_do_not_meet() public { bytes32 id = start(5e6, 12); vm.warp(civil(2027, 1, 1)); assertEq(take(id), 0); vm.warp(T0 + 21 days - 1); assertEq(take(id), 0); vm.warp(T0 + 21 days); assertEq(take(id), 5e6); }
    /// Opened on any day of a month, the next month can be taken from its 22nd at the latest.
    function test_the_22nd_reaches_everybody() public { for (uint256 mo = 1; mo <= 12; mo++) for (uint256 d = 1; d <= 28; d += 3) { vm.warp(civil(2027, mo, d) + 86399); bytes32 id = start(reader, 1000 + mo * 40 + d, 1, 2); (uint256 y, uint256 n) = mo == 12 ? (2028, uint256(1)) : (uint256(2027), mo + 1); vm.warp(civil(y, n, 22)); assertEq(take(id), 1); } }

    function crowd(uint256 n) internal returns (bytes32[] memory l) { l = new bytes32[](n); for (uint256 i; i < n; i++) { address a = vm.addr(100 + i); ready(a); l[i] = start(a, 7, uint96(1e6 * (i + 1)), 12); } }
    /// One who cannot pay, one who has ended it, one who stopped allowing it: the rest are taken.
    function test_all_in_one_and_nobody_stops_the_rest() public {
        bytes32[] memory l = crowd(6); uint256 before = c.balanceOf(to); vm.warp(civil(2027, 1, 25));
        address poor = vm.addr(101); vm.startPrank(poor); c.approve(address(this), type(uint256).max); vm.stopPrank(); c.transferFrom(poor, address(0xDEAD), c.balanceOf(poor)); vm.prank(vm.addr(102)); c.approve(address(m), 0); vm.prank(vm.addr(103)); m.cancel(one(l[3]));
        vm.expectEmit(address(m)); emit Monthly.Missed(l[1], 2027 * 12); vm.expectEmit(address(m)); emit Monthly.Missed(l[2], 2027 * 12); vm.prank(to); uint256 got = m.charge(l); assertEq(got, 1e6 + 5e6 + 6e6); assertEq(c.balanceOf(to) - before, got); assertEq(last(l[1]), 2026 * 12 + 11);
        /* the money arrives later in the month */ c.mint(poor, 5e6); vm.prank(to); assertEq(m.charge(l), 2e6); vm.prank(to); assertEq(m.charge(l), 0);
    }
    function test_the_same_one_named_twice() public { bytes32 id = start(5e6, 12); vm.warp(civil(2027, 1, 25)); bytes32[] memory l = new bytes32[](3); l[0] = l[1] = l[2] = id; vm.prank(to); assertEq(m.charge(l), 5e6); }
    function test_somebody_elses_among_them_stops_it_all() public { bytes32 id = start(5e6, 12); vm.prank(reader); bytes32 other = m.open(bytes32(uint256(2)), address(0xCAFE), 5e6, 12); vm.warp(civil(2027, 1, 25)); bytes32[] memory l = new bytes32[](2); l[0] = id; l[1] = other; vm.prank(to); vm.expectRevert(Monthly.NotAllowed.selector); m.charge(l); assertEq(last(id), 2026 * 12 + 11); }
    /// A site finds the payment of a plan as the transfer just before its mark.
    function test_the_mark_follows_its_transfer() public { bytes32[] memory l = crowd(2); vm.warp(civil(2027, 1, 25)); vm.recordLogs(); vm.prank(to); m.charge(l); Vm.Log[] memory g = vm.getRecordedLogs(); assertEq(g.length, 4); for (uint256 i; i < 2; i++) { assertEq(g[2 * i].emitter, address(c)); assertEq(g[2 * i + 1].topics[0], Monthly.Charged.selector); assertEq(g[2 * i + 1].topics[1], l[i]); assertEq(address(uint160(uint256(g[2 * i].topics[1]))), vm.addr(100 + i)); } }
    function test_coming_back_in_gets_nothing() public { Thief th = new Thief(); Monthly n = new Monthly(IERC20(address(th))); vm.prank(reader); bytes32 id = n.open(0, address(th), 5e6, 12); th.aim(n, id); vm.warp(civil(2027, 1, 25)); assertEq(th.go(), 5e6); assertEq(th.got(), 0); }
    function test_cost() public { bytes32[] memory l = crowd(100); vm.warp(civil(2027, 1, 25)); vm.cool(address(m)); vm.cool(address(c)); vm.prank(to); uint256 g = gasleft(); m.charge(l); g -= gasleft(); emit log_named_uint("gas for each of 100", g / 100); assertLt(g / 100, 60_000); }

    // ---- ending

    function test_the_reader_ends_it() public { bytes32 id = start(5e6, 12); vm.prank(reader); m.cancel(one(id)); vm.prank(reader); m.cancel(one(id)); vm.warp(civil(2027, 1, 25)); assertEq(take(id), 0); assertEq(end(id), 0); }
    function test_the_author_ends_them() public { bytes32[] memory l = crowd(4); vm.prank(to); m.cancel(l); for (uint256 i; i < 4; i++) assertEq(end(l[i]), 0); vm.warp(civil(2027, 1, 25)); vm.prank(to); assertEq(m.charge(l), 0); }
    function test_nobody_else_ends_it(address x) public { vm.assume(x != reader && x != to); bytes32 id = start(5e6, 12); vm.prank(x); vm.expectRevert(Monthly.NotAllowed.selector); m.cancel(one(id)); assertGt(end(id), 0); }

    // ---- all at once

    function test_all_at_once() public { bytes32[] memory l = crowd(5); vm.prank(reader); bytes32 other = m.open(0, address(0xCAFE), 5e6, 12); vm.prank(to); m.cancelAll(to); bytes32 later = start(5e6, 12); vm.warp(civil(2027, 1, 25)); vm.prank(to); assertEq(m.charge(l), 0); assertEq(take(later), 5e6); vm.prank(address(0xCAFE)); assertEq(m.charge(one(other)), 5e6); }
    function test_nobody_else_ends_all(address x) public { vm.assume(x != to); vm.prank(x); vm.expectRevert(Monthly.NotAllowed.selector); m.cancelAll(to); }
    function test_the_last_round_is_the_last() public { vm.startPrank(to); for (uint256 i; i < 255; i++) m.cancelAll(to); vm.expectRevert(); m.cancelAll(to); vm.stopPrank(); bytes32 id = start(5e6, 12); vm.warp(civil(2027, 1, 25)); assertEq(take(id), 5e6); }

    // ---- a company

    address seat = address(0x5EA7); address boss = address(0xB055);
    function company() internal returns (Company co, bytes32 id, address led) { co = new Company(); led = address(co.ledger()); co.seat(seat, true); co.manage(boss, true); vm.prank(reader); id = m.open(bytes32(uint256(9)), led, 5e6, 12); vm.warp(civil(2027, 1, 25)); }
    function test_a_holder_or_a_manager_comes_for_the_company() public { (, bytes32 id, address led) = company(); vm.prank(seat); assertEq(m.charge(one(id)), 5e6); assertEq(c.balanceOf(led), 10e6); assertEq(c.balanceOf(seat), 0); vm.prank(boss); assertEq(m.charge(one(id)), 0); vm.warp(civil(2027, 2, 25)); vm.prank(boss); assertEq(m.charge(one(id)), 5e6); assertEq(c.balanceOf(led), 15e6); assertEq(c.balanceOf(boss), 0); }
    function test_a_stranger_does_not(address x) public { (Company co, bytes32 id, address led) = company(); vm.assume(x != seat && x != boss && x != led); vm.prank(x); vm.expectRevert(Monthly.NotAllowed.selector); m.charge(one(id)); co; }
    function test_who_has_left_does_not() public { (Company co, bytes32 id,) = company(); co.seat(seat, false); co.manage(boss, false); address[2] memory l = [seat, boss]; for (uint256 i; i < 2; i++) { vm.prank(l[i]); vm.expectRevert(Monthly.NotAllowed.selector); m.charge(one(id)); } }
    function test_one_of_the_company_ends_nothing_alone() public { (Company co, bytes32 id, address led) = company(); address[2] memory l = [seat, boss]; for (uint256 i; i < 2; i++) { vm.startPrank(l[i]); vm.expectRevert(Monthly.NotAllowed.selector); m.cancel(one(id)); vm.expectRevert(Monthly.NotAllowed.selector); m.cancelAll(led); vm.stopPrank(); } vm.prank(reader); m.cancel(one(id)); assertEq(end(id), 0); co; }
    function test_the_company_ends_one_or_all() public { (Company co, bytes32 id, address led) = company(); vm.prank(reader); bytes32 b = m.open(bytes32(uint256(10)), led, 1e6, 12); co.act(address(m), abi.encodeCall(m.cancel, (one(id)))); assertEq(end(id), 0); vm.warp(civil(2027, 2, 25)); vm.prank(seat); assertEq(m.charge(one(b)), 1e6); vm.expectEmit(address(m)); emit Monthly.AllCancelled(led, address(co)); co.act(address(m), abi.encodeCall(m.cancelAll, (led))); vm.warp(civil(2027, 3, 25)); vm.prank(seat); assertEq(m.charge(one(b)), 0); }
    function test_a_company_ends_only_its_own() public { (Company co,,) = company(); (, bytes32 id2, address led2) = company2(); vm.expectRevert(Monthly.NotAllowed.selector); co.act(address(m), abi.encodeCall(m.cancelAll, (led2))); vm.expectRevert(Monthly.NotAllowed.selector); co.act(address(m), abi.encodeCall(m.cancel, (one(id2)))); vm.expectRevert(Monthly.NotAllowed.selector); co.act(address(m), abi.encodeCall(m.cancelAll, (to))); }
    function company2() internal returns (Company co, bytes32 id, address led) { co = new Company(); led = address(co.ledger()); vm.prank(reader); id = m.open(bytes32(uint256(11)), led, 5e6, 12); }
    /// Somebody with a seat in two companies takes for both in one go, and each gets its own.
    function test_two_companies_in_one_go() public { (Company a, bytes32 x, address la) = company(); (Company b, bytes32 y, address lb) = company2(); b.seat(seat, true); vm.warp(civil(2027, 2, 25)); bytes32[] memory l = new bytes32[](3); l[0] = x; l[1] = y; l[2] = x; vm.prank(seat); assertEq(m.charge(l), 10e6); assertEq(c.balanceOf(la), 10e6); assertEq(c.balanceOf(lb), 10e6); b.seat(seat, false); vm.warp(civil(2027, 3, 25)); vm.prank(seat); vm.expectRevert(Monthly.NotAllowed.selector); m.charge(l); a; }
    /// A payee whose code answers nonsense is a payee without a company. (The one that answers 2 to
    /// everything names the address 2 its company, which nobody can call from; nobody else is let in.)
    function test_odd_answers_open_nothing(uint8 k, address x) public { address odd = address(new Odd(k % 7)); vm.assume(x != odd && x != reader && x != address(0) && x != address(2)); vm.prank(reader); bytes32 id = m.open(bytes32(uint256(12)), odd, 5e6, 12); vm.warp(civil(2027, 1, 25)); vm.prank(x); vm.expectRevert(Monthly.NotAllowed.selector); m.charge{gas: 3e6}(one(id)); vm.prank(x); vm.expectRevert(Monthly.NotAllowed.selector); m.cancelAll{gas: 3e6}(odd); vm.prank(odd); assertEq(m.charge(one(id)), 5e6); }

    // ---- whatever happens

    /// Any run of visits takes at most one payment a calendar month, none past the end.
    function testFuzz_any_schedule(uint8 months, uint32[40] calldata gaps, uint96 amount) public {
        months = uint8(bound(months, 1, 12)); amount = uint96(bound(amount, 1, 1e10)); bytes32 id = start(amount, months); uint256 first = m.monthOf(block.timestamp); bool[400] memory taken; taken[0] = true; uint256 n = 1; uint256 lastAt = block.timestamp;
        for (uint256 i; i < 40; i++) { vm.warp(block.timestamp + bound(gaps[i], 1, 40 days)); if (take(id) > 0) { uint256 k = m.monthOf(block.timestamp) - first; assertLt(k, months); assertFalse(taken[k]); assertGe(block.timestamp - lastAt, 21 days); taken[k] = true; lastAt = block.timestamp; n++; } }
        assertLe(n, months); assertEq(c.balanceOf(to), n * uint256(amount)); assertEq(c.balanceOf(address(m)), 0);
    }
}

/// Readers, authors who come for whatever they like, empty wallets and time, in any order.
contract Hand is Test {
    Coin public c; Monthly public m; bytes32[] public ids; mapping(bytes32 => uint256) public most; mapping(bytes32 => uint256) public got; mapping(bytes32 => mapping(uint256 => uint256)) public inMonth; mapping(bytes32 => bool) public dead; mapping(address => uint256) public spent; mapping(address => uint256) public minted; uint256 public worst; uint256 salt;
    constructor(Coin c_, Monthly m_) { c = c_; m = m_; for (uint256 i = 1; i < 5; i++) { address p = vm.addr(i); c.mint(p, 1e10); minted[p] = 1e10; vm.prank(p); c.approve(address(m), type(uint256).max); } }
    function begin(uint8 who, uint8 to, uint96 a, uint8 n) external { address p = vm.addr(bound(who, 1, 4)); a = uint96(bound(a, 1, 1e9)); n = uint8(bound(n, 1, 12)); vm.prank(p); try m.open(bytes32(++salt), address(uint160(0xA000 + to % 3)), a, n) returns (bytes32 id) { ids.push(id); most[id] = uint256(a) * n; got[id] = a; inMonth[id][m.monthOf(block.timestamp)] = 1; spent[p] += a; } catch {} }
    /// An author comes for all that are theirs, some twice.
    function collect(uint8 to, uint8 twice) external {
        address a = address(uint160(0xA000 + to % 3)); uint256 n; for (uint256 i; i < ids.length; i++) { (,, address t,,,,) = m.plans(ids[i]); if (t == a) n++; } if (n == 0) return; bytes32[] memory l = new bytes32[](n + 1); uint256 k; uint24[] memory before = new uint24[](n + 1);
        for (uint256 i; i < ids.length; i++) { (,, address t, uint24 last,,,) = m.plans(ids[i]); if (t == a) { before[k] = last; l[k++] = ids[i]; } } l[n] = l[twice % n]; uint256 had = c.balanceOf(a); vm.prank(a); uint256 taken = m.charge(l); if (c.balanceOf(a) - had != taken) worst = 1; uint24 now_ = m.monthOf(block.timestamp);
        for (uint256 i; i < n; i++) { (address p, uint96 v,, uint24 last,,,) = m.plans(l[i]); if (last != before[i]) { if (dead[l[i]] || last != now_ || ++inMonth[l[i]][last] > 1) worst = 2; got[l[i]] += v; spent[p] += v; } }
    }
    function stop(uint256 i, bool author) external { if (ids.length == 0) return; bytes32[] memory l = new bytes32[](1); l[0] = ids[i % ids.length]; (address p,, address t,,,,) = m.plans(l[0]); vm.prank(author ? t : p); m.cancel(l); dead[l[0]] = true; }
    function fill(uint8 who, uint32 v) external { address p = vm.addr(bound(who, 1, 4)); c.mint(p, v); minted[p] += v; }
    function allow(uint8 who, uint96 v) external { vm.prank(vm.addr(bound(who, 1, 4))); c.approve(address(m), v); }
    function wait_(uint32 s) external { vm.warp(block.timestamp + bound(s, 1, 45 days)); }
    function count() external view returns (uint256) { return ids.length; }
}
contract MonthlyInvariant is Test {
    Hand h; Coin c; Monthly m;
    function setUp() public { vm.warp(1798434000); c = new Coin(); m = new Monthly(IERC20(address(c))); h = new Hand(c, m); targetContract(address(h)); }
    function invariant_never_more_than_agreed() public view { uint256 n = h.count(); uint256 all; for (uint256 i; i < n; i++) { bytes32 id = h.ids(i); assertLe(h.got(id), h.most(id)); all += h.got(id); } assertEq(c.balanceOf(address(m)), 0); assertEq(h.worst(), 0); uint256 paid; for (uint256 k; k < 3; k++) paid += c.balanceOf(address(uint160(0xA000 + k))); assertEq(paid, all); for (uint256 k = 1; k < 5; k++) assertEq(c.balanceOf(vm.addr(k)), h.minted(vm.addr(k)) - h.spent(vm.addr(k))); }
}
