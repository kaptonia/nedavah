// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatProxy} from "./FiatLike.sol";

/// The payee's rhythm at its closest, and the same payments read off a clock that is not UTC.
contract MonthlyRhythmTest is Test {
    FiatLogic internal c;
    Monthly internal m;
    address internal reader = address(0x4EAD);
    address internal to = address(0xB0B);
    uint256 internal constant JAN31_LAST = 1801439999; // 2027-01-31 23:59:59 UTC

    function setUp() public {
        c = FiatLogic(address(new FiatProxy()));
        m = new Monthly(IERC20(address(c)));
        c.mint(reader, 1e12);
        vm.prank(reader);
        c.approve(address(m), type(uint256).max);
    }

    function open(uint256 at, uint8 months) internal returns (bytes32[] memory l) {
        vm.warp(at);
        l = new bytes32[](1);
        vm.prank(reader);
        l[0] = m.open(bytes32(at), to, 5e6, months);
    }

    function take(uint256 at, bytes32[] memory l) internal returns (bool) {
        vm.warp(at);
        vm.prank(to);
        return m.charge(l) != 0;
    }

    /// Four months in 63 days, from the last second of January: 21 days apart each time, one to
    /// a month, and a fifth only with the first second of May.
    function test_four_months_in_sixty_three_days_and_no_closer() public {
        bytes32[] memory l = open(JAN31_LAST, 12);
        uint256 t = JAN31_LAST;
        for (uint24 i = 1; i < 4; i++) {
            assertFalse(take(t + 21 days - 1, l));
            t += 21 days;
            assertTrue(take(t, l));
            assertEq(m.monthOf(t), m.monthOf(JAN31_LAST) + i);
        }
        assertEq(t, JAN31_LAST + 63 days);
        assertFalse(take(t + 21 days, l)); // still April
        uint256 may = JAN31_LAST + 1 + (28 + 31 + 30) * 1 days;
        assertFalse(take(may - 1, l));
        assertTrue(take(may, l));
    }

    /// A payee that takes as early as it may, from any second on: the total is the months agreed,
    /// no two closer than 21 days, no month twice and none skipped.
    function testFuzz_the_greediest_payee_gets_the_months_agreed(uint32 at, uint8 months) public {
        months = uint8(bound(months, 1, 12));
        uint256 t = bound(at, 1, 4e9);
        uint24 first = m.monthOf(t);
        bytes32[] memory l = open(t, months);
        uint256 end = t + 400 days;
        uint256 n = 1;
        for (uint256 x = t; x < end;) {
            uint256 next = x + 21 days;
            if (m.monthOf(next) == m.monthOf(x)) {
                next = (next / 1 days) * 1 days;
                while (m.monthOf(next) == m.monthOf(x)) next += 1 days;
            }
            if (n < months) {
                assertFalse(take(next - 1, l));
                assertTrue(take(next, l));
                assertEq(m.monthOf(next), first + n);
                n++;
            } else assertFalse(take(next, l));
            x = next;
        }
        assertEq(c.balanceOf(to), 5e6 * uint256(months));
    }

    /// One calendar month of a clock ahead of or behind UTC can hold two payments, never three:
    /// opened at 07:00 on 1 February where it is eight hours later, taken again on the 22nd there;
    /// opened on 7 February where it is eight hours earlier, taken again on the 28th there.
    function test_two_payments_in_one_month_of_another_clock() public {
        bytes32[] memory l = open(JAN31_LAST - 3599, 12);
        assertEq(m.monthOf(JAN31_LAST - 3599 + 8 hours), m.monthOf(JAN31_LAST) + 1);
        uint256 t = JAN31_LAST - 3599 + 21 days;
        assertTrue(take(t, l));
        assertEq(m.monthOf(t + 8 hours), m.monthOf(JAN31_LAST) + 1);
        uint256 march = JAN31_LAST + 1 + 28 days;
        l = open(march - 21 days, 12);
        assertTrue(take(march, l));
        assertEq(m.monthOf(march - 8 hours), m.monthOf(march - 21 days - 8 hours));
    }

    /// The reader's hand in the block before: an allowance taken back leaves the plan alive for a
    /// later visit in the month, a cancellation leaves nothing to come for.
    function test_taking_back_the_allowance_is_not_an_end() public {
        bytes32[] memory l = open(JAN31_LAST, 12);
        uint256 t = JAN31_LAST + 21 days;
        vm.prank(reader);
        c.approve(address(m), 0);
        assertFalse(take(t, l));
        vm.prank(reader);
        c.approve(address(m), type(uint256).max);
        assertTrue(take(t + 1, l));
        vm.prank(reader);
        m.cancel(l);
        assertFalse(take(t + 30 days, l));
    }

    /// Ended in the last second of a month, the next month is not reached; a second later the
    /// payee may have been there first, for that month and no other.
    function test_ending_at_the_border_of_a_month() public {
        uint256 march = JAN31_LAST + 1 + 28 days;
        bytes32[] memory l = open(JAN31_LAST - 10 days, 12);
        vm.warp(march - 1);
        uint256 s = vm.snapshotState();
        vm.prank(reader);
        m.cancel(l);
        assertFalse(take(march, l));
        vm.revertToState(s);
        assertTrue(take(march, l));
        vm.prank(reader);
        m.cancel(l);
        assertFalse(take(march + 31 days, l));
        assertEq(c.balanceOf(to), 10e6);
    }
}
