// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {CompanyPlans} from "./CompanyPlans.sol";
import {Chelek} from "../src/Chelek.sol";
import {ChelekWallet} from "../src/ChelekWallet.sol";
import {ChelekBook} from "../src/ChelekBook.sol";

/// Every address a company of the standard has, as the payee of a plan, and every party of a
/// company, as the one who comes: who takes, who ends, and where the money stands afterwards.
contract PayeesTest is CompanyPlans {
    address internal D = address(0xD0D0);

    function setUp() public {
        setUpPlans();
    }

    // ---- who comes

    /// One seat is enough, from the block it arrives in to the block it leaves in.
    function test_one_seat_takes_for_as_long_as_it_is_held() public {
        bytes32 id = plan(led);
        later();
        takesNothing(D, id);
        vm.prank(C);
        co.transferSeats(D, 1);
        takes(D, id, led);
        endsNothing(D, id, led);
        later();
        takes(C, id, led); // C kept three
        vm.prank(D);
        co.transferSeats(C, 1);
        later();
        takesNothing(D, id);
    }

    /// The addresses of the company that hold no seat take nothing, and end nothing.
    function test_the_companys_own_addresses_that_do_not_take() public {
        bytes32 id = plan(led);
        address book = openBook();
        address[2] memory l = [co.wallet(), book];
        later();
        for (uint256 i; i < 2; i++) {
            takesNothing(l[i], id);
            endsNothing(l[i], id, led);
        }
        takesNothing(address(co), id); // it ends, and does not take
        vm.prank(address(co));
        m.cancel(one(id));
        assertTrue(ended(id));
    }

    function upperTable() internal returns (Chelek up) {
        CharterValues memory u = defaultCharter();
        u.charterHash = keccak256("an upper table's holder");
        u.seats = 10;
        u.holders = new Chelek.Holder[](1);
        u.holders[0] = Chelek.Holder(D, 10);
        up = foundCompany(u);
        vm.prank(C);
        co.transferSeats(address(up), 2);
    }

    /// A company that holds a seat takes by its own proposal; its holders do not in its stead,
    /// and any of them stops, through it, a proposal to end the plans.
    function test_a_company_that_holds_a_seat() public {
        bytes32 id = plan(led);
        Chelek up = upperTable();
        later();
        takesNothing(D, id);
        uint256 had = c.balanceOf(led);
        uint256 p = post(up, D, oneCall(address(m), abi.encodeCall(m.charge, (one(id)))));
        warpPast(up, p);
        up.executeProposal(p);
        assertEq(c.balanceOf(led) - had, 5e6);
        endsNothing(address(up), id, led);
        p = post(co, A, oneCall(address(m), abi.encodeCall(m.cancelAll, (led))));
        vm.prank(D);
        up.objectUpstream(address(co), p, new address[](0));
        warpPast(co, p);
        vm.expectRevert(Chelek.NotPending.selector);
        co.executeProposal(p);
        assertFalse(ended(id));
    }

    /// A manager posts the end of all plans as anyone of the table does: silence passes it, one
    /// holder's objection or the manager's dismissal kills it.
    function test_a_managers_proposal_to_end_all() public {
        address boss = address(0xB055);
        bytes32 id = plan(led);
        appoint(boss);
        bytes memory d = abi.encodeCall(m.cancelAll, (led));
        uint256 p = post(co, boss, oneCall(address(m), d));
        vm.prank(C);
        co.object(p);
        warpPast(co, p);
        vm.expectRevert(Chelek.NotPending.selector);
        co.executeProposal(p);
        p = post(co, boss, oneCall(address(m), d));
        vm.prank(C);
        co.dismiss(boss);
        warpPast(co, p);
        vm.expectRevert(Chelek.ManagerGone.selector);
        co.executeProposal(p);
        assertFalse(ended(id));
        appoint(boss);
        p = post(co, boss, oneCall(address(m), d));
        bytes32 meanwhile = plan(led);
        warpPast(co, p);
        co.executeProposal(p);
        bytes32 after_ = plan(led); // in the same block
        assertTrue(ended(id));
        assertTrue(ended(meanwhile));
        assertFalse(ended(after_));
        later();
        takes(boss, after_, led);
    }

    // ---- where it goes

    /// The company's wallet names the company as the ledger does: its people take, the company
    /// ends, and a holder's sweep brings what came there home to the ledger.
    function test_the_wallet_as_payee() public {
        address w = co.wallet();
        bytes32 id = plan(w);
        later();
        takes(C, id, w);
        takesNothing(D, id);
        endsNothing(A, id, w);
        vm.prank(C);
        ChelekWallet(w).sweep(address(c));
        assertEq(c.balanceOf(led), 10e6);
        passed(co, A, oneCall(address(m), abi.encodeCall(m.cancelAll, (w))));
        assertTrue(ended(id));
    }

    /// The company itself names no company: only its own proposal takes or ends, and what came
    /// there goes to the ledger by anyone's hand.
    function test_the_company_as_payee() public {
        bytes32 id = plan(address(co));
        later();
        takesNothing(A, id);
        passed(co, A, oneCall(address(m), abi.encodeCall(m.charge, (one(id)))));
        assertEq(c.balanceOf(address(co)), 10e6);
        co.rescue(address(c));
        assertEq(c.balanceOf(address(co)), 0);
        assertEq(c.balanceOf(led), 10e6);
        passed(co, A, oneCall(address(m), abi.encodeCall(m.cancel, (one(id)))));
        assertTrue(ended(id));
    }

    function openBook() internal returns (address) {
        ChelekBook logicOfBooks = ChelekBook(deployThrough(keccak256("chelek/1/book"), type(ChelekBook).creationCode));
        return logicOfBooks.open(address(co));
    }

    /// The company's book of bids names the company too: its people take, into the book.
    function test_the_book_of_bids_as_payee() public {
        address book = openBook();
        bytes32 id = plan(book);
        later();
        takes(B, id, book);
        endsNothing(B, id, book);
        assertEq(c.balanceOf(led), 0);
        assertEq(c.balanceOf(book), 10e6);
        passed(co, A, oneCall(address(m), abi.encodeCall(m.cancelAll, (book))));
        assertTrue(ended(id));
    }

    /// A ledger that does not stand yet is a plain address; once its company is founded, the
    /// company's people take from the plans opened before.
    function test_a_ledger_paid_before_it_stands() public {
        CharterValues memory u = defaultCharter();
        u.charterHash = keccak256("not founded yet");
        address company_ = companyAddress(u);
        address l = create2Address(company_, bytes32(uint256(1)), keccak256(proxyInitcode(address(ledgerLogic))));
        bytes32 id = plan(l);
        later();
        takesNothing(A, id);
        Chelek x = foundCompany(u);
        assertEq(x.ledger(), l);
        takes(A, id, l);
    }

    // ---- a company that has moved on

    /// A company that has named its successor acts no more, so it ends no plan any more: its
    /// holders still take into its ledger, and each reader ends their own.
    function test_a_company_that_named_its_successor_ends_nothing() public {
        bytes32 id = plan(led);
        uint256 named = post(co, A, oneCall(address(co), abi.encodeCall(co.setSuccessor, (address(0x5CC)))));
        uint256 p = post(co, A, oneCall(address(m), abi.encodeCall(m.cancelAll, (led))));
        vm.prank(A);
        co.affirm(named);
        vm.prank(B);
        co.affirm(named);
        warpPast(co, p);
        co.executeProposal(named);
        vm.expectRevert(Chelek.Closed.selector);
        co.executeProposal(p);
        vm.prank(A);
        vm.expectRevert(Chelek.Closed.selector);
        co.propose(0, noCalls(), address(0), 0, noIssue(), 0);
        later();
        takes(C, id, led);
        vm.prank(reader);
        m.cancel(one(id));
        assertTrue(ended(id));
    }

    /// The proposal that names the successor ends the plans in the same act.
    function test_ending_all_in_the_act_that_names_the_successor() public {
        bytes32 id = plan(led);
        Chelek.Call[] memory calls = new Chelek.Call[](2);
        calls[0] = Chelek.Call(address(m), 0, abi.encodeCall(m.cancelAll, (led)));
        calls[1] = Chelek.Call(address(co), 0, abi.encodeCall(co.setSuccessor, (address(0x5CC))));
        passed(co, A, calls);
        assertTrue(ended(id));
        assertEq(co.successor(), address(0x5CC));
    }
}
