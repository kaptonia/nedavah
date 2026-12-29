// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatCoin} from "./support/FiatCoin.sol";

/// A payee that is its own company; each of its three answers may come by a revert with the same bytes.
contract Refuser {
    uint256 public by;
    function set(uint256 k) external { by = k; }
    function company() external view { uint256 a = uint160(address(this)); bool no = by == 1; assembly { mstore(0, a) if no { revert(0, 32) } return(0, 32) } }
    function holds(address) external view { bool no = by == 2; bool yes = by != 3 && by != 4; assembly { mstore(0, 1) if no { revert(0, 32) } mstore(0, yes) return(0, 32) } }
    function managerOf(address) external view { bool no = by == 3 || by == 2; assembly { mstore(0, 1) mstore(32, 1) mstore(64, 96) mstore(96, 0) if no { revert(0, 128) } return(0, 128) } }
}
contract OtherTill { address public immutable who; bool public no; constructor(address a) { who = a; } function set(bool b) external { no = b; }
    function company() external view { uint256 a = uint160(who); bool r = no; assembly { mstore(0, a) if r { revert(0, 32) } return(0, 32) } } }

/// Words that come with a revert are no answer: they name no company and admit nobody.
contract MonthlyRevertsTest is Test {
    FiatLogic c; Monthly m; address reader = address(0x4EAD); address who = address(0x5EA1); bytes32[] l = new bytes32[](1);
    function setUp() public {
        vm.warp(1798434000); c = FiatLogic(address(new FiatCoin(address(new FiatLogic())))); m = new Monthly(IERC20(address(c)));
        c.mint(reader, 1e9); c.set(reader, address(m), 1e9);
    }
    function test_words_that_come_with_a_revert_admit_nobody() public {
        Refuser r = new Refuser(); vm.prank(reader); l[0] = m.open(0, address(r), 5e6, 12); vm.warp(1798434000 + 28 days);
        for (uint256 k = 1; k < 4; k++) { r.set(k); vm.prank(who); vm.expectRevert(Monthly.NotAllowed.selector); m.charge(l); }
        // the same words without the revert do: a seat, or a manager
        uint256 s = vm.snapshotState();
        r.set(0); vm.prank(who); assertEq(m.charge(l), 5e6); vm.revertToState(s);
        r.set(4); vm.prank(who); assertEq(m.charge(l), 5e6);
    }
    function test_a_company_named_by_a_revert_ends_nothing() public {
        OtherTill t = new OtherTill(who); vm.prank(reader); l[0] = m.open(0, address(t), 5e6, 12); t.set(true);
        vm.startPrank(who); vm.expectRevert(Monthly.NotAllowed.selector); m.cancelAll(address(t)); vm.expectRevert(Monthly.NotAllowed.selector); m.cancel(l);
        t.set(false); m.cancel(l); m.cancelAll(address(t)); vm.stopPrank();
    }
}
