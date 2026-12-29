// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {CompanyPlans} from "./CompanyPlans.sol";
import {Chelek} from "../src/Chelek.sol";
import {ChelekWallet} from "../src/ChelekWallet.sol";

/// A company of the standard as the reader: it opens by a passed proposal, holds the money of the
/// coming months at its own address, and ends the plan by a proposal like every other act.
contract CompanyReaderTest is CompanyPlans {
    address internal author = address(0xA0704);
    bytes32 internal id;

    function setUp() public {
        setUpPlans();
        c.mint(co.wallet(), 60e6);
        Chelek.Call[] memory calls = new Chelek.Call[](3);
        calls[0] = Chelek.Call(co.wallet(), 0, abi.encodeCall(ChelekWallet.pay, (address(c), address(co), 60e6)));
        calls[1] = Chelek.Call(address(c), 0, abi.encodeWithSignature("approve(address,uint256)", address(m), 60e6));
        calls[2] = Chelek.Call(address(m), 0, abi.encodeCall(m.open, (0, author, 5e6, 12)));
        passed(co, A, calls);
        id = keccak256(abi.encode(address(co), bytes32(0)));
        assertEq(c.balanceOf(author), 5e6);
        assertEq(c.balanceOf(address(co)), 55e6);
    }

    /// The author takes from it as from anybody; none of its people ends the plan alone.
    function test_a_company_reads_and_ends_by_proposal() public {
        later();
        takes(author, id, author);
        endsNothing(A, id, author);
        endsNothing(co.wallet(), id, author);
        endsNothing(led, id, author);
        passed(co, A, oneCall(address(m), abi.encodeCall(m.cancel, (one(id)))));
        assertTrue(ended(id));
        later();
        vm.prank(author);
        assertEq(m.charge(one(id)), 0);
    }

    /// While the proposal to end runs its window, the plan stands: at most the month is taken.
    function test_a_month_taken_while_the_end_is_being_decided() public {
        later();
        uint256 p = post(co, A, oneCall(address(m), abi.encodeCall(m.cancel, (one(id)))));
        takes(author, id, author);
        warpPast(co, p);
        co.executeProposal(p);
        assertTrue(ended(id));
        assertEq(c.balanceOf(author), 10e6);
    }

    /// What waits at the company's address goes home to its ledger by anyone's hand; the author
    /// then finds nothing, and the plan is as it was.
    function test_the_money_can_be_brought_home_without_a_proposal() public {
        later();
        co.rescue(address(c));
        assertEq(c.balanceOf(led), 55e6);
        vm.prank(author);
        assertEq(m.charge(one(id)), 0);
        assertFalse(ended(id));
        assertEq(c.balanceOf(author), 5e6);
    }

    /// Once it has named its successor it ends no plan of its own either; bringing the money home
    /// is what stops the payments.
    function test_a_reader_company_that_named_its_successor() public {
        uint256 p = post(co, A, oneCall(address(m), abi.encodeCall(m.cancel, (one(id)))));
        passed(co, B, oneCall(address(co), abi.encodeCall(co.setSuccessor, (address(0x5CC)))));
        vm.expectRevert(Chelek.Closed.selector);
        co.executeProposal(p);
        later();
        takes(author, id, author);
        co.rescue(address(c));
        later();
        vm.prank(author);
        assertEq(m.charge(one(id)), 0);
        assertFalse(ended(id));
    }

    /// Paying its own ledger, which `open` cannot tell from a stranger's, moves the company's money
    /// to the company's seats and nowhere else.
    function test_a_company_that_reads_itself() public {
        passed(co, A, oneCall(address(m), abi.encodeCall(m.open, (bytes32(uint256(1)), led, 5e6, 12))));
        bytes32 own = keccak256(abi.encode(address(co), bytes32(uint256(1))));
        later();
        takes(C, own, led);
        assertEq(c.balanceOf(led), 10e6);
        assertEq(c.balanceOf(address(co)), 45e6);
        vm.prank(address(co)); // reader and company of the payee at once
        m.cancel(one(own));
        assertTrue(ended(own));
    }
}
