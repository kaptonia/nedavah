// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test, Vm} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatCoin} from "./support/FiatCoin.sol";

/// What an opening tells those who read along: the plan with its terms and both its months, then
/// the coin's own Transfer, then the month as taken; three logs in that order and no other.
contract MonthlyOpenedTest is Test {
    function test_an_opening_tells_the_terms_then_the_payment_then_the_month() public {
        vm.warp(1798434000); // 28 December 2026
        FiatLogic c = FiatLogic(address(new FiatCoin(address(new FiatLogic()))));
        Monthly m = new Monthly(IERC20(address(c)));
        address reader = address(0x4EAD); address to = address(0xB0B);
        c.mint(reader, 1e9); c.set(reader, address(m), 1e9);
        vm.recordLogs(); vm.prank(reader); bytes32 id = m.open("one", to, 5e6, 3);
        Vm.Log[] memory g = vm.getRecordedLogs();
        assertEq(g.length, 3);
        assertEq(g[0].emitter, address(m)); assertEq(g[0].topics.length, 4); assertEq(g[0].topics[0], keccak256("Opened(bytes32,address,address,uint96,uint24,uint24)"));
        assertEq(g[0].topics[1], id); assertEq(g[0].topics[2], bytes32(uint256(uint160(reader)))); assertEq(g[0].topics[3], bytes32(uint256(uint160(to))));
        assertEq(g[0].data, abi.encode(5e6, 2026 * 12 + 11, 2027 * 12 + 1), "the amount, December, February");
        assertEq(g[1].emitter, address(c)); assertEq(g[1].topics[0], keccak256("Transfer(address,address,uint256)"));
        assertEq(g[2].emitter, address(m)); assertEq(g[2].topics[0], keccak256("Charged(bytes32,uint24)")); assertEq(g[2].topics[1], id); assertEq(g[2].data, abi.encode(2026 * 12 + 11));
    }
}
