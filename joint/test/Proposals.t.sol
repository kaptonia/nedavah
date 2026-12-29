// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Vm} from "forge-std/Test.sol";
import {CompanyPlans} from "./CompanyPlans.sol";
import {IMonthly} from "./Real.t.sol";
import {MONTHLY_BUILD} from "./Where.sol";
import {FiatLogic, FiatProxy} from "./FiatLike.sol";
import {Chelek} from "../src/Chelek.sol";

/// What a company orders of Monthly in one proposal, what stops the order, and what it matters
/// that anybody executes it, at a time and with a gas limit of their choosing.
contract ProposalsTest is CompanyPlans {
    function setUp() public {
        setUpPlans();
    }

    /// Posted by `who` with a window of its own: six weeks of office hours, and as long again to execute.
    function postSlow(Chelek x, address who, Chelek.Call[] memory calls) internal returns (uint256 id) {
        vm.prank(who);
        id = x.propose(6 * 40 hours, calls, address(0), 0, noIssue(), 0);
    }

    function cancelAll(address to) internal view returns (Chelek.Call memory) {
        return Chelek.Call(address(m), 0, abi.encodeCall(m.cancelAll, (to)));
    }

    function two(bytes32 a, bytes32 b) internal pure returns (bytes32[] memory l) {
        l = new bytes32[](2);
        (l[0], l[1]) = (a, b);
    }

    function test_several_rounds_in_one_act() public {
        bytes32 id = plan(led);
        Chelek.Call[] memory l = new Chelek.Call[](3);
        for (uint256 i; i < 3; i++) l[i] = cancelAll(led);
        passed(co, A, l);
        assertEq(m.rounds(led), 3);
        assertTrue(ended(id));
        bytes32 fresh = plan(led);
        later();
        vm.prank(C);
        assertEq(m.charge(two(id, fresh)), 5e6);
    }

    /// A list with a plan of another payee in it undoes the whole act, the round before it too;
    /// one the reader has ended meanwhile does not stand in the way.
    function test_a_strangers_plan_undoes_the_act_and_an_ended_one_does_not() public {
        bytes32 mine = plan(led);
        bytes32 gone = plan(led);
        bytes32 foreign = plan(address(0xA07));
        Chelek.Call[] memory l = new Chelek.Call[](2);
        l[0] = cancelAll(led);
        l[1] = Chelek.Call(address(m), 0, abi.encodeCall(m.cancel, (two(mine, foreign))));
        uint256 p = post(co, A, l);
        uint256 q = post(co, A, oneCall(address(m), abi.encodeCall(m.cancel, (two(gone, mine)))));
        warpPast(co, p);
        vm.expectRevert();
        co.executeProposal(p);
        assertEq(m.rounds(led), 0);
        assertFalse(ended(mine));
        vm.prank(reader);
        m.cancel(one(gone));
        co.executeProposal(q);
        assertTrue(ended(mine));
        assertFalse(ended(foreign));
    }

    /// The company itself does not come for its ledger; made its own manager it does, by proposal.
    function test_taking_and_ending_in_one_act() public {
        bytes32 id = plan(led);
        Chelek.Call[] memory l = new Chelek.Call[](2);
        l[0] = Chelek.Call(address(m), 0, abi.encodeCall(m.charge, (one(id))));
        l[1] = cancelAll(led);
        later();
        uint256 p = post(co, A, l);
        warpPast(co, p);
        vm.expectRevert();
        co.executeProposal(p);
        assertFalse(ended(id));
        appoint(address(co));
        uint256 had = c.balanceOf(led);
        passed(co, A, l);
        assertEq(c.balanceOf(led) - had, 5e6);
        assertTrue(ended(id));
    }

    /// Between the deadline and the expiry somebody has to execute. One who would rather not
    /// gains at most the months that fall in between, and any other hand, the reader's too, ends it.
    function test_the_end_waits_for_a_hand() public {
        bytes32 id = plan(led);
        bytes32 other = plan(led);
        uint256 p = postSlow(co, A, oneCall(address(m), abi.encodeCall(m.cancelAll, (led))));
        (,,, uint256 deadline, uint256 expiry,,,,,,) = co.proposalOf(p);
        uint256 s = vm.snapshotState();
        vm.warp(deadline);
        takes(C, id, led);
        vm.warp(expiry);
        takes(C, id, led);
        vm.prank(reader);
        m.cancel(one(other));
        co.executeProposal(p);
        assertTrue(ended(id));
        vm.revertToState(s);
        vm.warp(deadline);
        vm.prank(reader);
        co.executeProposal(p);
        assertTrue(ended(id));
        vm.revertToState(s);
        vm.warp(expiry + 1);
        vm.expectRevert(Chelek.AfterExpiry.selector);
        co.executeProposal(p);
        assertFalse(ended(id));
    }

    /// Opened just before the end of all: the first month is paid and nothing after it.
    function test_opened_in_the_block_that_ends_all() public {
        plan(led);
        uint256 p = post(co, A, oneCall(address(m), abi.encodeCall(m.cancelAll, (led))));
        warpPast(co, p);
        uint256 had = c.balanceOf(reader);
        bytes32 id = plan(led);
        co.executeProposal(p);
        for (uint256 i; i < 13; i++) {
            later();
            vm.prank(A);
            assertEq(m.charge(one(id)), 0);
        }
        assertEq(had - c.balanceOf(reader), 5e6);
    }

    /// A manager's order that was finalized stands though the manager is dismissed afterwards;
    /// until it is executed the company's people still come.
    function test_a_finalized_end_outlives_the_managers_dismissal() public {
        address boss = address(0xB055);
        appoint(boss);
        bytes32 id = plan(led);
        later();
        uint256 p = post(co, boss, oneCall(address(m), abi.encodeCall(m.cancelAll, (led))));
        warpPast(co, p);
        co.finalize(p);
        vm.prank(C);
        co.dismiss(boss);
        takesNothing(boss, id);
        takes(C, id, led);
        co.executeProposal(p);
        assertTrue(ended(id));
    }

    /// Whoever executes sets the gas. With a coin that costs what this one costs, the month is
    /// taken or nothing happened: no limit spends the proposal on a mark.
    function test_no_gas_limit_spends_a_proposal_that_takes() public {
        FiatLogic f = FiatLogic(address(new FiatProxy()));
        bytes memory code = abi.encodePacked(vm.getCode(MONTHLY_BUILD), abi.encode(address(f)));
        address a;
        assembly { a := create(0, add(code, 32), mload(code)) }
        m = IMonthly(a);
        f.mint(reader, 1e12);
        vm.prank(reader);
        f.approve(a, type(uint256).max);
        bytes32[] memory l = new bytes32[](4);
        for (uint256 i; i < 4; i++) l[i] = plan(address(co));
        later();
        uint256 p = post(co, A, oneCall(a, abi.encodeCall(m.charge, (l))));
        warpPast(co, p);
        uint256 s = vm.snapshotState();
        uint256 took;
        uint256 undone;
        for (uint256 g = 60_000; g < 500_000; g += 500) {
            address[4] memory cold = [a, address(f), address(co), address(logic)];
            for (uint256 i; i < 4; i++) vm.cool(cold[i]);
            (bool ok,) = address(co).call{gas: g}(abi.encodeCall(co.executeProposal, (p)));
            if (ok) {
                took++;
                assertEq(f.balanceOf(address(co)), 40e6);
            } else {
                undone++;
                assertEq(f.balanceOf(address(co)), 20e6);
            }
            vm.revertToState(s);
        }
        assertGt(took, 0);
        assertGt(undone, 0);
        emit log_named_uint("limits that took all", took);
        emit log_named_uint("limits that undid all", undone);
    }
}
