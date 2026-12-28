// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";

contract Coin {
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;
    uint8 public mode;
    function set(uint8 m) external { mode = m; }
    function mint(address a, uint256 v) external { balanceOf[a] += v; }
    function approve(address s, uint256 v) external returns (bool) { allowance[msg.sender][s] = v; return true; }
    function transferFrom(address f, address t, uint256 v) external returns (bool) {
        if (mode == 1) return false;
        allowance[f][msg.sender] -= v;
        balanceOf[f] -= v;
        balanceOf[t] += v;
        return true;
    }
}
contract Wallet {
    address immutable who;
    constructor(address w) { who = w; }
    function isValidSignature(bytes32 d, bytes calldata s) external view returns (bytes4) {
        (bytes32 r, bytes32 ss) = abi.decode(s, (bytes32, bytes32));
        return ecrecover(d, uint8(s[64]), r, ss) == who ? bytes4(0x1626ba7e) : bytes4(0);
    }
    function approve(Coin c, address s) external { c.approve(s, type(uint256).max); }
}
/// Answers everything, with too little or with the wrong thing.
contract Mute { fallback() external {} }
/// Tries to come back in while it is being paid from.
contract Thief {
    Monthly m; bytes32 id; bool public got;
    function aim(Monthly m_, bytes32 id_) external { m = m_; id = id_; }
    function transferFrom(address, address, uint256) external returns (bool) { if (address(m) != address(0)) try m.charge(id) { got = true; } catch {} return true; }
}

contract MonthlyTest is Test {
    Coin c; Monthly m;
    uint256 constant PK = 0xA11CE; address payer; address to = address(0xB0B); address trig = address(0x7719);
    uint256 constant T0 = 1798434000; // 2026-12-28
    function setUp() public { vm.warp(T0); c = new Coin(); m = new Monthly(IERC20(address(c))); payer = vm.addr(PK); c.mint(payer, 1e12); vm.prank(payer); c.approve(address(m), type(uint256).max); }

    function terms(uint96 a, uint8 n) internal view returns (Monthly.Terms memory) { return Monthly.Terms(payer, to, a, n, trig, 1, block.timestamp + 1 hours); }
    function sign(uint256 k, bytes32 what) internal view returns (bytes memory) { (uint8 v, bytes32 r, bytes32 s) = vm.sign(k, keccak256(abi.encodePacked("\x19\x01", m.separator(), what))); return abi.encodePacked(r, s, v); }
    function start(uint96 a, uint8 n) internal returns (bytes32 id) { Monthly.Terms memory t = terms(a, n); bytes memory s = sign(PK, m.idOf(t)); vm.prank(trig); id = m.open(t, s); }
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

    function test_open_takes_the_first_month_wallet_to_wallet() public { bytes32 id = start(5e6, 12); assertEq(c.balanceOf(to), 5e6); assertEq(c.balanceOf(address(m)), 0); (address p, uint96 a, address t, uint24 last, uint24 end, uint40 at) = m.plans(id); assertEq(p, payer); assertEq(a, 5e6); assertEq(t, to); assertEq(last, 2026 * 12 + 11); assertEq(end, last + 11); assertEq(at, T0); }
    function test_the_reader_can_open_alone() public { Monthly.Terms memory t = terms(5e6, 1); vm.prank(payer); m.open(t, ""); assertEq(c.balanceOf(to), 5e6); }
    function test_nobody_else_opens() public { Monthly.Terms memory t = terms(5e6, 1); bytes memory s = sign(PK, m.idOf(t)); vm.prank(address(0xBAD)); vm.expectRevert(Monthly.NotAllowed.selector); m.open(t, s); }
    function test_a_plan_opens_once_even_after_cancelling() public { Monthly.Terms memory t = terms(5e6, 3); bytes memory s = sign(PK, m.idOf(t)); vm.startPrank(trig); bytes32 id = m.open(t, s); vm.expectRevert(Monthly.Used.selector); m.open(t, s); vm.stopPrank(); vm.prank(payer); m.cancel(id, ""); vm.prank(trig); vm.expectRevert(Monthly.Used.selector); m.open(t, s); }
    function test_late_terms() public { Monthly.Terms memory t = terms(5e6, 3); bytes memory s = sign(PK, m.idOf(t)); vm.warp(t.deadline + 1); vm.prank(trig); vm.expectRevert(Monthly.Late.selector); m.open(t, s); }
    function test_bad_terms() public { for (uint256 i; i < 6; i++) { Monthly.Terms memory t = terms(5e6, 3); if (i == 0) t.to = address(0); if (i == 1) t.to = payer; if (i == 2) t.amount = 0; if (i == 3) t.months = 0; if (i == 4) t.months = 13; if (i == 5) t.trigger = address(0); vm.prank(payer); vm.expectRevert(Monthly.BadTerms.selector); m.open(t, ""); } }
    /// Whatever one member of the terms becomes, the signature no longer holds.
    function testFuzz_signature_covers_every_member(uint8 which, uint256 x) public {
        Monthly.Terms memory t = terms(5e6, 3); bytes memory s = sign(PK, m.idOf(t)); which = which % 5; x = bound(x, 1, type(uint64).max);
        if (which == 0) t.to = address(uint160(uint256(keccak256(abi.encode(x))))); if (which == 1) { vm.assume(x != t.amount); t.amount = uint96(x); } if (which == 2) { x = bound(x, 1, 12); vm.assume(x != 3); t.months = uint8(x); } if (which == 3) { vm.assume(x != t.salt); t.salt = x; } if (which == 4) t.deadline += x;
        vm.prank(trig); vm.expectRevert(Monthly.Signature.selector); m.open(t, s);
    }
    function test_another_trigger_cannot_use_the_signature() public { Monthly.Terms memory t = terms(5e6, 3); bytes memory s = sign(PK, m.idOf(t)); t.trigger = address(0xBAD); vm.prank(address(0xBAD)); vm.expectRevert(Monthly.Signature.selector); m.open(t, s); }
    function test_not_on_another_chain_or_contract() public { Monthly.Terms memory t = terms(5e6, 3); bytes memory s = sign(PK, m.idOf(t)); vm.chainId(999); vm.prank(trig); vm.expectRevert(Monthly.Signature.selector); m.open(t, s); vm.chainId(31337); Monthly n = new Monthly(IERC20(address(c))); vm.prank(trig); vm.expectRevert(Monthly.Signature.selector); n.open(t, s); }
    function test_mirrored_and_malformed_signatures() public {
        Monthly.Terms memory t = terms(5e6, 3); bytes32 d = keccak256(abi.encodePacked("\x19\x01", m.separator(), m.idOf(t))); (uint8 v, bytes32 r, bytes32 s) = vm.sign(PK, d);
        bytes32 s2 = bytes32(0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141 - uint256(s)); bytes[5] memory bad = [abi.encodePacked(r, s2, v == 27 ? uint8(28) : uint8(27)), abi.encodePacked(r, s, v - 27), abi.encodePacked(r, s), bytes(""), new bytes(65)];
        for (uint256 i; i < 5; i++) { vm.prank(trig); vm.expectRevert(Monthly.Signature.selector); m.open(t, bad[i]); }
        t.payer = address(0); vm.prank(trig); vm.expectRevert(Monthly.Signature.selector); m.open(t, new bytes(65));
    }
    function test_contract_wallets() public {
        Wallet w = new Wallet(payer); c.mint(address(w), 1e9); w.approve(c, address(m)); Monthly.Terms memory t = terms(5e6, 3); t.payer = address(w); bytes memory s = sign(PK, m.idOf(t)); vm.prank(trig); bytes32 id = m.open(t, s); assertEq(c.balanceOf(to), 5e6);
        bytes32 what = keccak256(abi.encode(m.CANCEL(), id)); m.cancel(id, sign(PK, what)); (,,,, uint24 end,) = m.plans(id); assertEq(end, 0);
        t.payer = address(new Mute()); s = sign(PK, m.idOf(t)); vm.prank(trig); vm.expectRevert(Monthly.Signature.selector); m.open(t, s);
    }
    /// An ordinary key that has code too (EIP-7702) still signs as a key.
    function test_a_key_with_code() public { vm.etch(payer, address(new Mute()).code); start(5e6, 3); assertEq(c.balanceOf(to), 5e6); }

    // ---- charging

    function test_a_year() public {
        bytes32 id = start(5e6, 12); uint256 y = 2027;
        for (uint256 k = 1; k <= 11; k++) { vm.warp(civil(y, k, 25) + 3 hours); vm.prank(trig); m.charge(id); assertEq(c.balanceOf(to), 5e6 * (k + 1)); vm.prank(trig); vm.expectRevert(Monthly.NotNow.selector); m.charge(id); }
        vm.warp(civil(2027, 12, 25)); vm.prank(trig); vm.expectRevert(Monthly.NotNow.selector); m.charge(id);
    }
    function test_only_the_trigger(address x) public { bytes32 id = start(5e6, 12); vm.assume(x != trig); vm.warp(T0 + 30 days); vm.prank(x); vm.expectRevert(Monthly.NotAllowed.selector); m.charge(id); }
    function test_an_unknown_plan(bytes32 id) public { vm.prank(trig); vm.expectRevert(Monthly.NotAllowed.selector); m.charge(id); vm.prank(address(0)); vm.expectRevert(Monthly.NotNow.selector); m.charge(id); vm.expectRevert(Monthly.NotAllowed.selector); m.cancel(id, ""); }
    function test_a_missed_month_is_gone() public { bytes32 id = start(5e6, 4); vm.warp(civil(2027, 3, 20)); vm.prank(trig); m.charge(id); assertEq(c.balanceOf(to), 10e6); vm.warp(civil(2027, 3, 31)); vm.prank(trig); vm.expectRevert(Monthly.NotNow.selector); m.charge(id); }
    function test_two_months_do_not_meet() public { bytes32 id = start(5e6, 12); vm.warp(civil(2027, 1, 1)); vm.prank(trig); vm.expectRevert(Monthly.NotNow.selector); m.charge(id); vm.warp(T0 + 21 days - 1); vm.prank(trig); vm.expectRevert(Monthly.NotNow.selector); m.charge(id); vm.warp(T0 + 21 days); vm.prank(trig); m.charge(id); }
    function test_a_payment_that_fails_leaves_the_month_open() public {
        bytes32 id = start(5e6, 12); vm.warp(civil(2027, 1, 25)); vm.prank(payer); c.approve(address(m), 0); vm.prank(trig); vm.expectRevert(); m.charge(id); c.set(1); vm.prank(trig); vm.expectRevert(Monthly.Unpaid.selector); m.charge(id); c.set(0); vm.prank(payer); c.approve(address(m), 5e6); vm.prank(trig); m.charge(id); assertEq(c.balanceOf(to), 10e6);
    }
    function test_coming_back_in_gets_nothing() public { Thief th = new Thief(); Monthly n = new Monthly(IERC20(address(th))); Monthly.Terms memory t = terms(5e6, 12); t.trigger = address(th); vm.prank(payer); bytes32 id = n.open(t, ""); th.aim(n, id); vm.warp(civil(2027, 1, 25)); vm.prank(address(th)); n.charge(id); assertFalse(th.got()); }

    // ---- cancelling

    function test_cancel_ends_it() public { bytes32 id = start(5e6, 12); vm.prank(payer); m.cancel(id, ""); vm.prank(payer); m.cancel(id, ""); vm.warp(civil(2027, 1, 25)); vm.prank(trig); vm.expectRevert(Monthly.NotNow.selector); m.charge(id); }
    function test_cancel_by_signature() public { bytes32 id = start(5e6, 12); bytes32 what = keccak256(abi.encode(m.CANCEL(), id)); bytes memory bad = sign(0xBAD, what); bytes memory good = sign(PK, what); vm.expectRevert(Monthly.Signature.selector); m.cancel(id, bad); vm.prank(trig); vm.expectRevert(Monthly.Signature.selector); m.cancel(id, ""); vm.prank(address(0xCAFE)); m.cancel(id, good); (,,,, uint24 end,) = m.plans(id); assertEq(end, 0); }
    /// The two things a reader signs cannot stand in for each other.
    function test_terms_and_cancel_are_told_apart() public { Monthly.Terms memory t = terms(5e6, 3); bytes memory s = sign(PK, m.idOf(t)); vm.prank(trig); bytes32 id = m.open(t, s); vm.expectRevert(Monthly.Signature.selector); m.cancel(id, s); }

    // ---- whatever happens

    /// Any run of visits by the trigger takes at most one payment a calendar month, none past the end.
    function testFuzz_any_schedule(uint8 months, uint32[40] calldata gaps, uint96 amount) public {
        months = uint8(bound(months, 1, 12)); amount = uint96(bound(amount, 1, 1e10)); bytes32 id = start(amount, months); uint256 first = m.monthOf(block.timestamp); bool[400] memory taken; taken[0] = true; uint256 n = 1; uint256 lastAt = block.timestamp;
        for (uint256 i; i < 40; i++) { vm.warp(block.timestamp + bound(gaps[i], 1, 40 days)); vm.prank(trig); try m.charge(id) { uint256 k = m.monthOf(block.timestamp) - first; assertLt(k, months); assertFalse(taken[k]); assertGe(block.timestamp - lastAt, 21 days); taken[k] = true; lastAt = block.timestamp; n++; } catch {} }
        assertLe(n, months); assertEq(c.balanceOf(to), n * uint256(amount)); assertEq(c.balanceOf(address(m)), 0);
    }
}

/// Readers, authors, a hostile trigger and time, in any order.
contract Hand is Test {
    Coin public c; Monthly public m; address public trig = address(0x7719); bytes32[] public ids; mapping(bytes32 => uint256) public most; mapping(bytes32 => uint256) public got; mapping(bytes32 => bool) public dead; mapping(address => uint256) public spent; uint256 public worst; uint256 salt;
    constructor(Coin c_, Monthly m_) { c = c_; m = m_; for (uint256 i = 1; i < 5; i++) { address p = vm.addr(i); c.mint(p, 1e15); vm.prank(p); c.approve(address(m), type(uint256).max); } }
    function begin(uint8 who, uint8 to, uint96 a, uint8 n) external { uint256 k = bound(who, 1, 4); a = uint96(bound(a, 1, 1e9)); n = uint8(bound(n, 1, 12)); Monthly.Terms memory t = Monthly.Terms(vm.addr(k), address(uint160(0xA000 + to % 3)), a, n, trig, ++salt, block.timestamp); (uint8 v, bytes32 r, bytes32 s) = vm.sign(k, keccak256(abi.encodePacked("\x19\x01", m.separator(), m.idOf(t)))); vm.prank(trig); bytes32 id = m.open(t, abi.encodePacked(r, s, v)); ids.push(id); most[id] = uint256(a) * n; got[id] = a; spent[t.payer] += a; }
    function charge(uint256 i) external { if (ids.length == 0) return; bytes32 id = ids[i % ids.length]; (address p, uint96 a,,,,) = m.plans(id); vm.prank(trig); try m.charge(id) { if (dead[id]) worst = 1; got[id] += a; spent[p] += a; } catch {} }
    function stop(uint256 i) external { if (ids.length == 0) return; bytes32 id = ids[i % ids.length]; (address p,,,,,) = m.plans(id); vm.prank(p); m.cancel(id, ""); dead[id] = true; }
    function wait_(uint32 s) external { vm.warp(block.timestamp + bound(s, 1, 45 days)); }
    function count() external view returns (uint256) { return ids.length; }
}
contract MonthlyInvariant is Test {
    Hand h; Coin c; Monthly m;
    function setUp() public { vm.warp(1798434000); c = new Coin(); m = new Monthly(IERC20(address(c))); h = new Hand(c, m); targetContract(address(h)); }
    function invariant_never_more_than_agreed() public view { uint256 n = h.count(); uint256 all; for (uint256 i; i < n; i++) { bytes32 id = h.ids(i); assertLe(h.got(id), h.most(id)); all += h.got(id); } assertEq(c.balanceOf(address(m)), 0); assertEq(h.worst(), 0); uint256 paid; for (uint256 k; k < 3; k++) paid += c.balanceOf(address(uint160(0xA000 + k))); assertEq(paid, all); for (uint256 k = 1; k < 5; k++) assertEq(c.balanceOf(vm.addr(k)), 1e15 - h.spent(vm.addr(k))); }
}
