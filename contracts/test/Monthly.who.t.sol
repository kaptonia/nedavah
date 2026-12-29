// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {PlainCoin} from "./Monthly.words.t.sol";
import {Company} from "./Monthly.t.sol";

/// Who may do what: every pair of an act and a person, both ways.
contract MonthlyWhoTest is Test {
    PlainCoin c;
    Monthly m;
    Company co;
    Company other;
    address led;
    address reader = address(0x4EAD);
    address wallet = address(0xA47);
    address seat = address(0x5EA7);
    address boss = address(0xB055);
    bytes32 a; // paid to a person's wallet
    bytes32 b; // paid to a company's ledger

    function setUp() public {
        vm.warp(1798434000);
        c = new PlainCoin();
        m = new Monthly(IERC20(address(c)));
        co = new Company();
        other = new Company();
        led = address(co.ledger());
        co.seat(seat, true);
        co.manage(boss, true);
        other.seat(address(0x07E4), true);
        c.mint(reader, 1e12);
        vm.startPrank(reader);
        c.approve(address(m), type(uint256).max);
        a = m.open("a", wallet, 5e6, 12);
        b = m.open("b", led, 5e6, 12);
        vm.stopPrank();
        vm.warp(1798434000 + 28 days);
    }

    function can(address who, bytes memory d) internal returns (bool ok) {
        uint256 s = vm.snapshotState();
        bytes memory out;
        vm.prank(who);
        (ok, out) = address(m).call(d);
        if (!ok) assertEq(bytes4(out), Monthly.NotAllowed.selector);
        vm.revertToState(s);
    }
    function one(bytes32 id) internal pure returns (bytes32[] memory l) { l = new bytes32[](1); l[0] = id; }

    function test_every_act_by_everybody() public {
        address[9] memory who = [reader, wallet, led, seat, boss, address(co), address(other), address(0x07E4), address(0xBAD)];
        //                 reader wallet ledger seat  boss  company other  its seat stranger
        bool[9] memory takeA = [false, true, false, false, false, false, false, false, false];
        bool[9] memory takeB = [false, false, true, true, true, false, false, false, false];
        bool[9] memory endA = [true, true, false, false, false, false, false, false, false];
        bool[9] memory endB = [true, false, true, false, false, true, false, false, false];
        bool[9] memory allA = [false, true, false, false, false, false, false, false, false];
        bool[9] memory allB = [false, false, true, false, false, true, false, false, false];
        for (uint256 i; i < 9; i++) {
            assertEq(can(who[i], abi.encodeCall(m.charge, (one(a)))), takeA[i]);
            assertEq(can(who[i], abi.encodeCall(m.charge, (one(b)))), takeB[i]);
            assertEq(can(who[i], abi.encodeCall(m.cancel, (one(a)))), endA[i]);
            assertEq(can(who[i], abi.encodeCall(m.cancel, (one(b)))), endB[i]);
            assertEq(can(who[i], abi.encodeCall(m.cancelAll, (wallet))), allA[i]);
            assertEq(can(who[i], abi.encodeCall(m.cancelAll, (led))), allB[i]);
            // a plan that was never opened belongs to nobody
            assertFalse(can(who[i], abi.encodeCall(m.charge, (one("none")))));
            assertFalse(can(who[i], abi.encodeCall(m.cancel, (one("none")))));
            assertFalse(can(who[i], abi.encodeCall(m.cancelAll, (address(0)))));
        }
    }
}
