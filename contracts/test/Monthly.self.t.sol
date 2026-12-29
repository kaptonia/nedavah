// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {PlainCoin} from "./Monthly.words.t.sol";

/// No plan names the contract itself as its payee: nothing that arrives there could ever leave.
contract MonthlySelfTest is Test {
    function test_the_contract_is_nobodys_payee() public {
        vm.warp(1798434000);
        PlainCoin c = new PlainCoin();
        Monthly m = new Monthly(IERC20(address(c)));
        address reader = address(0x4EAD);
        c.mint(reader, 5e6);
        vm.startPrank(reader);
        c.approve(address(m), 5e6);
        try m.open(0, address(m), 5e6, 1) {} catch {}
        vm.stopPrank();
        assertEq(c.balanceOf(address(m)), 0);
        assertEq(c.balanceOf(reader), 5e6);
    }
}
