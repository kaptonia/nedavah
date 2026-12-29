// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test, Vm} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatProxy} from "./FiatLike.sol";

/// What is lost and won by coming before, after or a block later than another's transaction.
contract MonthlyOrderTest is Test {
    FiatLogic c;
    Monthly m;
    address reader;
    uint256 key;
    address to = address(0xB0B);
    address other = address(0x0DD);
    address stranger = address(0xBAD);
    uint256 constant T0 = 1798434000; // 28 December 2026
    uint256 constant JAN1 = 1798761600;
    uint256 constant FEB1 = JAN1 + 31 days;
    uint256 constant MAR1 = FEB1 + 28 days;

    function setUp() public {
        vm.warp(T0);
        c = FiatLogic(address(new FiatProxy()));
        m = new Monthly(IERC20(address(c)));
        (reader, key) = makeAddrAndKey("reader");
        c.mint(reader, 1000e6);
    }
    function allow(uint256 v) internal { vm.prank(reader); c.approve(address(m), v); }
    function start(uint256 salt, address payee, uint8 n) internal returns (bytes32) { vm.prank(reader); return m.open(bytes32(salt), payee, 5e6, n); }
    function one(bytes32 id) internal pure returns (bytes32[] memory l) { l = new bytes32[](1); l[0] = id; }
    function take(address who, bytes32 id) internal returns (uint256) { vm.prank(who); return m.charge(one(id)); }
    function leave(bytes32 id) internal { vm.prank(reader); m.cancel(one(id)); }
    function plan(bytes32 id) internal view returns (uint24 last, uint24 end, uint40 at) { (,,, last, end, at,) = m.plans(id); }
    function signed(uint256 v, uint256 nonce) internal view returns (uint8 a, bytes32 r, bytes32 s) { return vm.sign(key, c.digest(reader, address(m), v, nonce, type(uint256).max)); }

    /// Whoever comes just before the reader leaves takes the one month that was due, if one was.
    function testFuzz_a_visit_ahead_of_a_leaving_takes_one_month_at_most(uint32 gap, uint32 late) public {
        allow(60e6);
        bytes32 id = start(0, to, 12);
        vm.warp(T0 + bound(gap, 0, 400 days));
        uint256 had = c.balanceOf(reader);
        take(to, id);
        take(to, id);
        leave(id);
        assertLe(had - c.balanceOf(reader), 5e6);
        had = c.balanceOf(reader);
        vm.warp(block.timestamp + late);
        assertEq(take(to, id), 0);
        assertEq(c.balanceOf(reader), had);
    }
    /// A leaving that is a block late over the border of a month costs the month that began, once.
    function test_a_leaving_over_the_border_of_a_month() public {
        allow(60e6);
        bytes32 id = start(0, to, 12);
        vm.warp(FEB1 - 12);
        assertEq(take(to, id), 5e6);
        uint256 s = vm.snapshotState();
        vm.warp(FEB1);
        assertEq(take(to, id), 0); // January was taken a block ago
        leave(id);
        vm.revertToState(s);
        vm.warp(MAR1 - 12);
        assertEq(take(to, id), 5e6);
        vm.warp(MAR1 + 30 days);
        assertEq(take(to, id), 5e6);
        leave(id);
        assertEq(c.balanceOf(to), 20e6);
    }
    /// Nobody can open or spoil a reader's opening from ahead: not under the same number, not by ending
    /// all plans of the payee, not by handing in the permission.
    function test_nothing_ahead_of_an_opening_changes_it() public {
        c.mint(stranger, 100e6);
        vm.startPrank(stranger);
        c.approve(address(m), 100e6);
        m.open(bytes32(uint256(7)), to, 1e6, 12);
        vm.stopPrank();
        vm.prank(to);
        m.cancelAll(to);
        (uint8 v, bytes32 r, bytes32 s) = signed(60e6, 0);
        vm.prank(stranger);
        c.permit(reader, address(m), 60e6, type(uint256).max, v, r, s);
        vm.prank(reader);
        bytes32 id = m.openWithPermit(bytes32(uint256(7)), to, 5e6, 12, 60e6, type(uint256).max, v, r, s);
        assertEq(c.allowance(reader, address(m)), 55e6);
        vm.warp(FEB1);
        assertEq(take(to, id), 5e6);
    }
    /// The permission handed in first and another payee's month taken before the opening: what is left is
    /// still enough for all that was agreed, since the permission counted that month in.
    function test_a_month_taken_between_the_permission_and_the_opening() public {
        allow(15e6);
        bytes32 old = start(1, other, 3); // 10e6 still to come
        vm.warp(FEB1);
        (uint8 v, bytes32 r, bytes32 s) = signed(5e6 + 15e6, 0); // one month left of the old one, three of the new
        c.permit(reader, address(m), 20e6, type(uint256).max, v, r, s);
        assertEq(take(other, old), 5e6);
        vm.prank(reader);
        bytes32 id = m.openWithPermit(0, to, 5e6, 3, 20e6, type(uint256).max, v, r, s);
        vm.warp(MAR1);
        assertEq(take(to, id), 5e6);
        vm.warp(MAR1 + 31 days);
        assertEq(take(to, id), 5e6);
        assertEq(c.allowance(reader, address(m)), 0);
    }
    /// An earlier permission that was never used, under the same nonce, handed in by a stranger: the later
    /// one fails, and the plan stands on the earlier sum. Nobody is paid more than was agreed.
    function test_an_earlier_permission_handed_in_ahead_of_the_later_one() public {
        (uint8 v0, bytes32 r0, bytes32 s0) = signed(5e6, 0);
        (uint8 v, bytes32 r, bytes32 s) = signed(60e6, 0);
        vm.prank(stranger);
        c.permit(reader, address(m), 5e6, type(uint256).max, v0, r0, s0);
        vm.prank(reader);
        bytes32 id = m.openWithPermit(0, to, 5e6, 12, 60e6, type(uint256).max, v, r, s);
        assertEq(c.allowance(reader, address(m)), 0);
        vm.warp(FEB1);
        assertEq(take(to, id), 0); // marked: the wallet no longer allows it
        allow(55e6);
        assertEq(take(to, id), 5e6);
    }
    /// A reader who takes back the allowance or the money ahead of the visit is marked; the payee loses the
    /// visit, the others are taken, and the month is there again once the wallet allows it.
    function test_a_reader_ahead_of_a_visit() public {
        allow(60e6);
        bytes32 id = start(0, to, 12);
        address second = address(0x2);
        c.mint(second, 100e6);
        vm.startPrank(second);
        c.approve(address(m), 100e6);
        bytes32 good = m.open(0, to, 5e6, 12);
        vm.stopPrank();
        vm.warp(FEB1);
        allow(0);
        bytes32[] memory l = new bytes32[](2);
        (l[0], l[1]) = (id, good);
        vm.prank(to);
        assertEq(m.charge(l), 5e6);
        allow(55e6);
        vm.prank(to);
        assertEq(m.charge(l), 5e6);
    }
    /// Ahead of the end of all or behind it: an opening behind it stands, one ahead of it is over with its
    /// first month paid.
    function test_an_opening_on_either_side_of_the_end_of_all() public {
        allow(120e6);
        bytes32 before = start(1, to, 12);
        vm.prank(to);
        m.cancelAll(to);
        bytes32 behind = start(2, to, 12);
        vm.warp(FEB1);
        assertEq(take(to, before), 0);
        assertEq(take(to, behind), 5e6);
    }
    /// A block's clock a few seconds off: a month begins and ends with the block's own time, and no pair of
    /// blocks fifteen seconds apart takes two.
    function testFuzz_seconds_either_way_take_no_second_month(uint32 at, uint8 off) public {
        allow(60e6);
        bytes32 id = start(0, to, 12);
        uint256 t = T0 + bound(at, 0, 360 days);
        vm.warp(t);
        uint256 a = take(to, id);
        vm.warp(t + bound(off, 0, 15));
        assertLe(a + take(to, id), 5e6);
    }

    /// The same visit put into another block after a reorganisation: into the next month, and it is that
    /// month that is taken; back before the opening, and nothing is.
    function test_a_visit_that_lands_in_another_month() public {
        allow(60e6);
        bytes32 id = start(0, to, 12);
        uint256 s = vm.snapshotState();
        vm.warp(FEB1 - 1);
        vm.expectEmit(address(m));
        emit Monthly.Charged(id, m.monthOf(FEB1) - 1);
        assertEq(take(to, id), 5e6);
        vm.revertToState(s);
        vm.warp(FEB1);
        vm.expectEmit(address(m));
        emit Monthly.Charged(id, m.monthOf(FEB1));
        assertEq(take(to, id), 5e6);
        vm.warp(FEB1 + 27 days);
        assertEq(take(to, id), 0);
        vm.warp(MAR1);
        assertEq(take(to, id), 5e6); // January is gone, March is not
    }
    /// An opening that lands a month later begins and ends a month later, for the same number of months.
    function test_an_opening_that_lands_in_another_month() public {
        allow(60e6);
        uint256 s = vm.snapshotState();
        for (uint256 i; i < 2; i++) {
            vm.warp(JAN1 - 1 + i);
            bytes32 id = start(0, to, 3);
            (uint24 last, uint24 end,) = plan(id);
            assertEq(last, m.monthOf(JAN1) - 1 + i);
            assertEq(end, last + 2);
            vm.revertToState(s);
        }
    }
    /// The shortest time a payee has for a month is the last week of February: seven days, and no less.
    function testFuzz_every_month_can_be_taken_for_seven_days(uint32 at) public {
        allow(60e6);
        uint256 t = T0 + bound(at, 0, 300 days);
        vm.warp(t);
        bytes32 id = start(0, to, 12);
        uint24 next = m.monthOf(t) + 1;
        uint256 due = t - t % 1 days;
        while (m.monthOf(due) < next) due += 1 days;
        if (due < t + 21 days) due = t + 21 days;
        vm.warp(due - 1);
        assertEq(take(to, id), 0);
        uint256 s = vm.snapshotState();
        vm.warp(due);
        assertEq(take(to, id), 5e6);
        vm.revertToState(s);
        vm.warp(due + 7 days - 1);
        assertEq(m.monthOf(block.timestamp), next);
        assertEq(take(to, id), 5e6);
    }
    /// A payee who cannot send for a whole month loses that month and no other; the reader pays for one less
    /// and the end stays where it was.
    function test_a_month_in_which_nobody_comes() public {
        allow(20e6);
        bytes32 id = start(0, to, 4); // December to March
        (, uint24 end,) = plan(id);
        vm.warp(FEB1 + 1);
        assertEq(take(to, id), 5e6);
        vm.warp(MAR1);
        assertEq(take(to, id), 5e6);
        vm.warp(MAR1 + 31 days);
        assertEq(take(to, id), 0);
        (, uint24 e,) = plan(id);
        assertEq(e, end);
        assertEq(c.balanceOf(to), 15e6);
        assertEq(c.allowance(reader, address(m)), 5e6); // stays with the reader, for no plan
    }

    /// In a list where some cannot pay, some are not due and some are named twice, every payment of the coin
    /// stands directly ahead of the contract's own word of it, and no other word stands between.
    function testFuzz_each_payment_stands_directly_ahead_of_its_month(uint256 seed) public {
        uint256 n = 12;
        bytes32[] memory l = new bytes32[](n);
        for (uint256 i; i < n; i++) {
            address r = address(uint160(0x9000 + i));
            c.mint(r, 100e6);
            vm.startPrank(r);
            c.approve(address(m), 100e6);
            l[i] = m.open(0, to, uint96(1e6 + i), 12);
            uint256 k = (seed >> (4 * i)) % 5;
            if (k == 1) c.approve(address(m), 0);
            if (k == 2) m.cancel(one(l[i]));
            if (k == 3 && i > 0) l[i] = l[i - 1];
            vm.stopPrank();
            if (k == 4) c.refuse(r, true);
        }
        vm.warp(FEB1);
        vm.recordLogs();
        vm.prank(to);
        uint256 taken = m.charge(l);
        Vm.Log[] memory g = vm.getRecordedLogs();
        uint256 sum;
        for (uint256 i; i < g.length; i++) {
            if (g[i].emitter == address(c)) {
                assertEq(g[i].topics[0], keccak256("Transfer(address,address,uint256)"));
                assertEq(g[i + 1].emitter, address(m));
                assertEq(g[i + 1].topics[0], Monthly.Charged.selector);
                (address payer, uint96 amount,,,,,) = m.plans(g[i + 1].topics[1]);
                assertEq(address(uint160(uint256(g[i].topics[1]))), payer);
                assertEq(abi.decode(g[i].data, (uint256)), amount);
                sum += amount;
            } else if (g[i].topics[0] == Monthly.Charged.selector) {
                assertEq(g[i - 1].emitter, address(c));
            } else assertEq(g[i].topics[0], Monthly.Missed.selector);
        }
        assertEq(sum, taken);
    }
}
