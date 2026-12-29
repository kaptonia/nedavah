// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {PlainCoin} from "./Monthly.words.t.sol";
import {Company} from "./Monthly.t.sol";

/// The table of the document, cell by cell: who comes, how the plan stands, and at what second,
/// against what is moved. The months are written out by hand and not taken from the contract.
contract MonthlyTableTest is Test {
    PlainCoin c;
    Monthly m;
    Company co;
    address led;
    address reader = address(0x4EAD);
    address seat = address(0x5EA7);
    address boss = address(0xB055);
    uint256[37] starts; // the first second of each month from January 2027 to January 2030

    function setUp() public {
        uint8[12] memory days_ = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        uint256 t = 1798761600; // 2027-01-01
        for (uint256 i; i < 37; i++) {
            starts[i] = t;
            t += (i == 13 ? 29 : days_[i % 12]) * 1 days; // 2028 is a leap year
        }
        vm.warp(starts[0]);
        c = new PlainCoin();
        m = new Monthly(IERC20(address(c)));
        co = new Company();
        led = address(co.ledger());
        co.seat(seat, true);
        co.manage(boss, true);
        c.mint(reader, 1e15);
        vm.prank(reader);
        c.approve(address(m), type(uint256).max);
    }

    function one(bytes32 id) internal pure returns (bytes32[] memory l) {
        l = new bytes32[](1);
        l[0] = id;
    }

    function opens(bytes32 salt, uint8 months) internal returns (bytes32) {
        vm.prank(reader);
        return m.open(salt, led, 5e6, months);
    }

    /// What moved, all of it from the reader to the ledger; `type(uint256).max` where refused.
    function visit(address who, bytes32 id) internal returns (uint256 moved) {
        (uint256 r, uint256 l) = (c.balanceOf(reader), c.balanceOf(led));
        vm.prank(who);
        try m.charge(one(id)) returns (uint256 got) {
            moved = got;
        } catch (bytes memory e) {
            assertEq(bytes4(e), Monthly.NotAllowed.selector);
            return type(uint256).max;
        }
        assertEq(r - c.balanceOf(reader), moved);
        assertEq(c.balanceOf(led) - l, moved);
        assertEq(c.balanceOf(address(m)), 0);
    }

    /// Opened at four kinds of second in each of two years' months, visited at five kinds of
    /// second in each of the four months from its own on.
    function test_when_a_month_is_due() public {
        for (uint256 i; i < 24; i++) {
            uint256 next = starts[i + 1];
            uint256[4] memory at = [starts[i], next - 21 days, next - 21 days + 1, next - 1];
            for (uint256 j; j < 4; j++) {
                vm.warp(at[j]);
                bytes32 id = opens(bytes32(i * 4 + j), 3);
                uint256 s = vm.snapshotState();
                for (uint256 k; k < 4; k++) {
                    uint256 from = starts[i + k];
                    uint256[5] memory when = [from, at[j] + 21 days - 1, at[j] + 21 days, from + 21 days, starts[i + k + 1] - 1];
                    for (uint256 n; n < 5; n++) {
                        if (when[n] < at[j] || when[n] < from || when[n] >= starts[i + k + 1]) continue;
                        vm.warp(when[n]);
                        bool due = k != 0 && k < 3 && when[n] >= at[j] + 21 days;
                        if (n == 3 && k != 0 && k < 3) assertTrue(due, "the 22nd");
                        assertEq(visit(seat, id), due ? 5e6 : 0);
                        assertEq(visit(boss, id), 0);
                        vm.revertToState(s);
                    }
                }
                vm.revertToState(s);
            }
        }
    }

    /// Every person before a plan in every state.
    function test_who_moves_what_in_every_state() public {
        address gone = address(0x601E);
        address[7] memory who = [led, seat, boss, reader, address(co), gone, address(0xBAD)];
        for (uint256 state; state < 7; state++) {
            vm.warp(starts[0]);
            bytes32 id = opens(bytes32(state), 3);
            uint256 due;
            if (state == 0) due = 5e6; // a month on
            if (state == 0) vm.warp(starts[1]);
            // state 1: in the month that was paid
            if (state == 2) vm.warp(starts[3]); // past the last month
            if (state == 3) { // ended by the reader
                vm.prank(reader);
                m.cancel(one(id));
                vm.warp(starts[1]);
            }
            if (state == 4) { // ended with all
                vm.prank(address(co));
                m.cancelAll(led);
                vm.warp(starts[1]);
            }
            if (state == 5) { // opened in the second all was ended
                vm.prank(address(co));
                m.cancelAll(led);
                id = opens("fresh", 3);
                due = 5e6;
                vm.warp(starts[1]);
            }
            if (state == 6) { // a month let go by brings one payment and not two
                due = 5e6;
                vm.warp(starts[2]);
            }
            for (uint256 i; i < 7; i++) {
                uint256 s = vm.snapshotState();
                assertEq(visit(who[i], id), i < 3 ? due : type(uint256).max);
                vm.revertToState(s);
            }
            // whatever the state, the reader's own end goes through and nothing is taken after it
            vm.prank(reader);
            m.cancel(one(id));
            for (uint256 k = 1; k < 13; k++) {
                vm.warp(starts[k] + 21 days);
                assertEq(visit(seat, id), 0);
            }
        }
    }
}
