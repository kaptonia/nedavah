// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";

/// The contract's months against a calendar that only ever adds the length of the next one.
contract MonthlyCalendarTest is Test {
    Monthly m;
    function setUp() public { m = new Monthly(IERC20(address(1))); }
    function leap(uint256 y) internal pure returns (bool) { return y % 400 == 0 || (y % 4 == 0 && y % 100 != 0); }
    function len(uint256 y, uint256 k) internal pure returns (uint256) { if (k == 1) return leap(y) ? 29 : 28; return k == 3 || k == 5 || k == 8 || k == 10 ? 30 : 31; }

    /// Both sides of every midnight at which a month begins.
    function edges(uint256 y, uint256 to, uint256 t) internal view returns (uint256) {
        for (; y < to; y++) for (uint256 k; k < 12; k++) {
            uint256 next = t + len(y, k) * 1 days;
            if (m.monthOf(t) != y * 12 + k || m.monthOf(next - 1) != y * 12 + k || m.monthOf(next) != y * 12 + k + 1) revert("a month begins elsewhere");
            t = next;
        }
        return t;
    }
    function test_every_month_from_1970_to_2800() public view { assertEq(edges(1970, 2800, 0), 26192246400); }
    /// The calendar repeats after 400 years of 146097 days, up to the last month the answer has room for.
    function testFuzz_an_era_later(uint256 era, uint64 t) public view {
        era = bound(era, 0, 3489); t = uint64(bound(t, 0, 146097 days - 1));
        assertEq(m.monthOf(era * 146097 days + t), uint256(m.monthOf(t)) + era * 4800);
    }
    /// Any second, against years walked one at a time.
    function testFuzz_any_second(uint256 t) public view {
        t = bound(t, 0, 13569465600); uint256 day = t / 1 days; uint256 y = 1970; while (day >= (leap(y) ? 366 : 365)) { day -= leap(y) ? 366 : 365; y++; }
        uint256 k; while (day >= len(y, k)) { day -= len(y, k); k++; } assertEq(m.monthOf(t), y * 12 + k);
    }
    /// It answers for every number, and never goes back while a plan's clock (uint40) runs.
    function testFuzz_it_always_answers(uint256 t, uint40 a, uint40 b) public view { m.monthOf(t); if (a > b) (a, b) = (b, a); assertLe(m.monthOf(a), m.monthOf(b)); }
    /// From any second of a month, 21 days later is before the 22nd of the next.
    function test_the_22nd_is_21_days_from_any_day_of_the_month_before() public view {
        uint256 t; for (uint256 y = 1970; y < 2400; y++) for (uint256 k; k < 12; k++) { uint256 next = t + len(y, k) * 1 days; if (next - 1 + m.APART() > next + 21 days) revert("too late"); t = next; }
    }
}
