// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatProxy} from "./FiatLike.sol";

/// Every state the coin can put a plan in: standing still, refusing one of the parties, too little
/// allowed, too little there, and every way a signed permission can fail.
contract MonthlyUsdcTest is Test {
    FiatLogic c; Monthly m;
    uint256 constant PK = 0xA11CE; address reader = vm.addr(PK); address other = address(0x0DD); address to = address(0xB0B);
    uint256 constant T0 = 1798434000; // 2026-12-28
    uint256 constant JAN = T0 + 28 days; // 2027-01-25
    uint24 constant M0 = 2026 * 12 + 11;

    function setUp() public { vm.warp(T0); c = FiatLogic(address(new FiatProxy())); m = new Monthly(IERC20(address(c))); ready(reader); ready(other); }
    function ready(address a) internal { c.mint(a, 1000e6); vm.prank(a); c.approve(address(m), 1000e6); }
    function start(address who, uint256 salt) internal returns (bytes32) { vm.prank(who); return m.open(bytes32(salt), to, 5e6, 12); }
    function one(bytes32 id) internal pure returns (bytes32[] memory l) { l = new bytes32[](1); l[0] = id; }
    function mark(bytes32 id) internal view returns (uint24 last, uint24 end, uint40 at) { (,,, last, end, at,) = m.plans(id); }
    function nothing(bytes32 id) internal view { for (uint256 i; i < 2; i++) assertEq(vm.load(address(m), bytes32(uint256(keccak256(abi.encode(id, 0))) + i)), 0); }

    /// The six states a payment fails in: 0 stands still, 1 refuses the reader, 2 the payee,
    /// 3 the contract, 4 nothing allowed, 5 nothing there.
    function spoil(uint256 k, bool on) internal {
        if (k == 0) c.pause(on);
        else if (k < 4) c.refuse([reader, to, address(m)][k - 1], on);
        else if (k == 4) { vm.prank(reader); c.approve(address(m), on ? 0 : 1000e6); }
        else if (on) c.burn(reader, c.balanceOf(reader)); else c.mint(reader, 1000e6);
    }

    function test_a_first_month_that_cannot_be_paid_leaves_nothing() public {
        for (uint256 k; k < 6; k++) {
            spoil(k, true); bytes32 id = m.idOf(reader, bytes32(k));
            vm.prank(reader); vm.expectRevert(); m.open(bytes32(k), to, 5e6, 12);
            nothing(id); assertEq(c.balanceOf(to), k * 5e6);
            spoil(k, false); assertEq(start(reader, k), id); // the name is still the reader's
        }
    }
    function test_a_month_that_cannot_be_paid_can_be_taken_later_in_it() public {
        bytes32 id = start(reader, 1); uint256 t = JAN;
        for (uint256 k; k < 6; k++) {
            vm.warp(t); spoil(k, true); (uint24 l0, uint24 e0, uint40 a0) = mark(id); uint256 had = c.balanceOf(to);
            vm.expectEmit(address(m)); emit Monthly.Missed(id, M0 + 1 + uint24(k)); vm.prank(to); assertEq(m.charge(one(id)), 0);
            (uint24 l1, uint24 e1, uint40 a1) = mark(id); assertEq(l0, l1); assertEq(e0, e1); assertEq(a0, a1); assertEq(c.balanceOf(to), had);
            spoil(k, false); vm.warp(t + 1 days); vm.prank(to); assertEq(m.charge(one(id)), 5e6); assertEq(c.balanceOf(to), had + 5e6);
            t += 30 days;
        }
    }
    /// Whoever comes is no party to the payment: the coin refusing them changes nothing.
    function test_the_payee_comes_while_another_reader_is_refused() public {
        bytes32[] memory l = new bytes32[](2); l[0] = start(reader, 1); l[1] = start(other, 1);
        for (uint256 k = 1; k < 6; k++) { if (k == 2 || k == 3) continue; uint256 s = vm.snapshotState(); vm.warp(JAN); spoil(k, true); vm.prank(to); assertEq(m.charge(l), 5e6); (uint24 a,,) = mark(l[0]); (uint24 b,,) = mark(l[1]); assertEq(a, M0); assertEq(b, M0 + 1); vm.revertToState(s); }
    }
    function test_the_reader_ends_it_in_every_state_of_the_coin() public {
        for (uint256 k; k < 6; k++) { bytes32 id = start(reader, k); spoil(k, true); vm.prank(reader); m.cancel(one(id)); (, uint24 e,) = mark(id); assertEq(e, 0); spoil(k, false); }
        uint256 had = c.balanceOf(to); vm.warp(JAN); for (uint256 k; k < 6; k++) { bytes32[] memory l = one(m.idOf(reader, bytes32(k))); vm.prank(to); assertEq(m.charge(l), 0); } assertEq(c.balanceOf(to), had);
    }

    // ---- the signed permission

    function sign(uint256 pk, address o, address s, uint256 v, uint256 n, uint256 d) internal view returns (uint8 vv, bytes32 r, bytes32 ss) { return vm.sign(pk, c.digest(o, s, v, n, d)); }
    /// Forged, for another spender, for another value, too old, for a later number: each fails, and
    /// with nothing allowed before, nothing is opened.
    function test_a_permission_that_fails_opens_nothing() public {
        vm.prank(reader); c.approve(address(m), 0); uint256 d = T0 + 1;
        for (uint256 k; k < 5; k++) {
            (uint8 v, bytes32 r, bytes32 s) = k == 0 ? sign(0xBAD, reader, address(m), 60e6, 0, d) : k == 1 ? sign(PK, reader, to, 60e6, 0, d) : k == 2 ? sign(PK, reader, address(m), 61e6, 0, d) : k == 3 ? sign(PK, reader, address(m), 60e6, 0, T0 - 1) : sign(PK, reader, address(m), 60e6, 1, d);
            vm.prank(reader); vm.expectRevert(); m.openWithPermit(0, to, 5e6, 12, 60e6, k == 3 ? T0 - 1 : d, v, r, s);
            nothing(m.idOf(reader, 0)); assertEq(c.nonces(reader), 0); assertEq(c.allowance(reader, address(m)), 0);
        }
    }
    /// The permission is the reader's and only sets an allowance: whoever else hands it in, by the
    /// coin or by opening a plan of their own, moves nothing of the reader's and stops nothing.
    function test_a_permission_in_other_hands_moves_nothing() public {
        vm.prank(reader); c.approve(address(m), 0); (uint8 v, bytes32 r, bytes32 s) = sign(PK, reader, address(m), 60e6, 0, T0 + 1);
        vm.prank(other); m.openWithPermit(0, address(0xBAD), 1e6, 12, 60e6, T0 + 1, v, r, s); // pays out of their own
        assertEq(c.balanceOf(reader), 1000e6); assertEq(c.allowance(reader, address(m)), 0); nothing(m.idOf(reader, 0));
        vm.prank(other); c.permit(reader, address(m), 60e6, T0 + 1, v, r, s);
        vm.prank(reader); bytes32 id = m.openWithPermit(0, to, 5e6, 12, 60e6, T0 + 1, v, r, s); assertEq(c.allowance(reader, address(m)), 55e6);
        /* and once more: the plan is there, the permission is spent */ vm.prank(reader); vm.expectRevert(Monthly.Used.selector); m.openWithPermit(0, to, 5e6, 12, 60e6, T0 + 1, v, r, s);
        vm.prank(reader); m.cancel(one(id)); vm.warp(JAN); vm.prank(to); assertEq(m.charge(one(id)), 0); assertEq(c.allowance(reader, address(m)), 55e6);
    }
    /// A permission not handed in when its plan failed can still be handed in by anybody. Allowed
    /// again, the contract still has no plan to take it by.
    function test_an_allowance_without_a_plan_is_nobodys() public {
        vm.prank(reader); c.approve(address(m), 0); (uint8 v, bytes32 r, bytes32 s) = sign(PK, reader, address(m), 60e6, 0, T0 + 1); c.refuse(to, true);
        vm.prank(reader); vm.expectRevert(); m.openWithPermit(0, to, 5e6, 12, 60e6, T0 + 1, v, r, s); c.refuse(to, false);
        vm.prank(other); c.permit(reader, address(m), 60e6, T0 + 1, v, r, s); vm.warp(JAN); bytes32 id = m.idOf(reader, 0);
        vm.prank(to); vm.expectRevert(Monthly.NotAllowed.selector); m.charge(one(id)); assertEq(c.balanceOf(reader), 1000e6);
    }
    /// All plans of a reader draw on one allowance; when it runs out the later ones are marked and stand as they were.
    function test_plans_share_one_allowance() public {
        bytes32[] memory l = new bytes32[](3); for (uint256 i; i < 3; i++) l[i] = start(reader, i); vm.prank(reader); c.approve(address(m), 10e6); vm.warp(JAN);
        vm.prank(to); assertEq(m.charge(l), 10e6); (uint24 x,, uint40 at) = mark(l[2]); assertEq(x, M0); assertEq(at, T0);
    }

    // ---- too little gas

    /// Whether the month is taken; either way the plan is one of the two whole ones.
    function whole(bytes32 id) internal view returns (bool taken) { (uint24 last, uint24 end, uint40 at) = mark(id); assertEq(end, M0 + 11); taken = last != M0; assertEq(last, taken ? M0 + 1 : M0); assertEq(at, taken ? JAN : T0); }
    /// With any amount of gas a visit ends in one of three ways, and never between them: nothing
    /// happened, every plan taken is paid and written down, or a plan is marked and stands as it was.
    function logic() internal view returns (address) { return address(uint160(uint256(vm.load(address(c), keccak256("org.zeppelinos.proxy.implementation"))))); }
    function gas_(bytes32[] memory l, uint256 from, uint256 until, uint256 step) internal {
        uint256 had = c.balanceOf(to); uint256 rich = c.balanceOf(reader) + c.balanceOf(other); uint256[3] memory seen;
        for (uint256 g = from; g < until; g += step) {
            uint256 s = vm.snapshotState(); vm.cool(address(m)); vm.cool(address(c)); vm.cool(logic()); vm.prank(to); (bool ok, bytes memory r) = address(m).call{gas: g}(abi.encodeCall(m.charge, (l))); uint256 n;
            for (uint256 i; i < l.length; i++) if (whole(l[i])) n++;
            assertEq(c.balanceOf(to), had + n * 5e6); assertEq(c.balanceOf(reader) + c.balanceOf(other), rich - n * 5e6);
            if (ok) assertEq(abi.decode(r, (uint256)), n * 5e6); else assertEq(n, 0);
            seen[!ok ? 0 : n == l.length ? 2 : 1]++; vm.revertToState(s);
        }
        emit log_named_uint("reverted", seen[0]); emit log_named_uint("went through with a plan marked", seen[1]); emit log_named_uint("took all", seen[2]);
    }
    function test_any_amount_of_gas_leaves_a_plan_whole() public { bytes32 id = start(reader, 1); c.burn(to, c.balanceOf(to)); vm.warp(JAN); gas_(one(id), 22_000, 130_000, 97); gas_(one(id), 62_000, 66_500, 1); }
    function test_any_amount_of_gas_leaves_two_plans_whole() public { bytes32[] memory l = new bytes32[](2); l[0] = start(reader, 1); l[1] = start(other, 1); c.burn(to, c.balanceOf(to)); vm.warp(JAN); gas_(l, 22_000, 190_000, 97); }
}
