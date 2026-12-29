// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {CompanyPlans} from "./CompanyPlans.sol";
import {IMonthly} from "./Real.t.sol";
import {Chelek} from "../src/Chelek.sol";
import {ChelekLedger} from "../src/ChelekLedger.sol";
import {ChelekWallet} from "../src/ChelekWallet.sol";

/// A payee of somebody's own writing that names a company it has nothing to do with.
contract Borrower {
    address public company;
    address internal immutable maker = msg.sender;

    constructor(address company_) { company = company_; }

    function name(address company_) external {
        require(msg.sender == maker);
        company = company_;
    }

    function act(address to, bytes calldata data) external returns (bool ok) {
        require(msg.sender == maker);
        (ok,) = to.call(data);
    }
}

/// What a payee gains by naming a true company of the standard as its own, and what the company
/// and its people gain or lose by being named.
contract NamesakeTest is CompanyPlans {
    Borrower internal f;
    bytes32 internal real;
    bytes32 internal borrowed;

    function setUp() public {
        setUpPlans();
        f = new Borrower(address(co));
        real = plan(led);
        borrowed = plan(address(f));
    }

    function both() internal view returns (bytes32[] memory l) {
        l = new bytes32[](2);
        (l[0], l[1]) = (real, borrowed);
    }

    /// The company's people may come for it; each coin goes where its reader agreed, and nobody
    /// of the company has more or less for it. The payee gains no say over the company's plans.
    function test_the_people_of_the_named_company() public {
        address boss = address(0xB055);
        appoint(boss);
        later();
        takes(C, borrowed, address(f));
        takes(boss, real, led);
        endsNothing(C, borrowed, address(f));
        assertFalse(f.act(address(m), abi.encodeCall(m.charge, (one(real)))));
        assertFalse(f.act(address(m), abi.encodeCall(m.cancel, (one(real)))));
        assertFalse(f.act(address(m), abi.encodeCall(m.cancelAll, (led))));
        later();
        uint256 a = c.balanceOf(led);
        uint256 b = c.balanceOf(address(f));
        vm.prank(C);
        assertEq(m.charge(both()), 10e6);
        assertEq(c.balanceOf(led) - a, 5e6);
        assertEq(c.balanceOf(address(f)) - b, 5e6);
        vm.prank(C);
        co.dismiss(boss);
        later();
        takesNothing(boss, borrowed);
        takesNothing(boss, real);
        f.name(address(0));
        takesNothing(C, borrowed);
        assertTrue(f.act(address(m), abi.encodeCall(m.charge, (one(borrowed)))));
    }

    /// The company's address ends the borrower's plans as it ends its own, and one end of all
    /// never reaches the other's.
    function test_the_named_company_ends_either_and_not_both() public {
        uint256 s = vm.snapshotState();
        passed(co, A, oneCall(address(m), abi.encodeCall(m.cancelAll, (led))));
        assertTrue(ended(real));
        assertFalse(ended(borrowed));
        vm.revertToState(s);
        passed(co, A, oneCall(address(m), abi.encodeCall(m.cancelAll, (address(f)))));
        assertFalse(ended(real));
        assertTrue(ended(borrowed));
        vm.revertToState(s);
        assertTrue(f.act(address(m), abi.encodeCall(m.cancelAll, (address(f)))));
        assertFalse(ended(real));
        assertTrue(ended(borrowed));
    }

    /// A borrowed plan in the company's list to end gives the borrower a hand on the proposal: it
    /// takes its word back and the whole act is undone. The end of all of the ledger has no such hand.
    function test_a_borrowed_plan_in_a_companys_list() public {
        uint256 p = post(co, A, oneCall(address(m), abi.encodeCall(m.cancel, (both()))));
        uint256 q = post(co, A, oneCall(address(m), abi.encodeCall(m.cancelAll, (led))));
        warpPast(co, q);
        uint256 s = vm.snapshotState();
        co.executeProposal(p); // while the word stands
        assertTrue(ended(real));
        assertTrue(ended(borrowed));
        vm.revertToState(s);
        f.name(address(0));
        vm.expectRevert(abi.encodeWithSelector(Chelek.CallFailed.selector, 0, abi.encodeWithSelector(IMonthly.NotAllowed.selector)));
        co.executeProposal(p);
        assertFalse(ended(real));
        co.executeProposal(q);
        assertTrue(ended(real));
        assertFalse(ended(borrowed));
    }

    /// A payee that names a payee that names the company: the word is followed one step and no further.
    function test_a_name_is_followed_once() public {
        Borrower g = new Borrower(address(f)); // f names the company, and is none
        bytes32 id = plan(address(g));
        later();
        takesNothing(A, id);
        endsNothing(address(co), id, address(g));
    }

    /// The true ledger and wallet: whose they are was written when the company was founded, and
    /// nobody writes it again, the company itself by a proposal included.
    function test_a_true_ledger_names_its_company_for_good() public {
        address w = co.wallet();
        address[5] memory l = [A, address(f), address(co), w, led];
        for (uint256 i; i < 5; i++) {
            vm.startPrank(l[i]);
            vm.expectRevert(ChelekLedger.Bound.selector);
            ChelekLedger(led).init();
            vm.expectRevert(ChelekWallet.Bound.selector);
            ChelekWallet(w).init();
            vm.stopPrank();
        }
        vm.expectRevert();
        co.found(bytes32(0), 1, 1, 0, allWeekMask(), new Chelek.Holder[](0));
        // the logic behind the proxies is anybody's to claim, and that reaches no proxy
        vm.prank(address(f));
        ledgerLogic.init();
        assertEq(ledgerLogic.company(), address(f));
        assertEq(ChelekLedger(led).company(), address(co));
        assertEq(ChelekWallet(w).company(), address(co));
    }
}
