// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {CompanyPlans} from "./CompanyPlans.sol";
import {IMonthly} from "./Real.t.sol";
import {Chelek} from "../src/Chelek.sol";
import {ChelekWallet} from "../src/ChelekWallet.sol";

/// A company as the reader: it opens by a proposal that brings the coin to its own address, and
/// that address is the payer. Who can end such a plan, what stops it, and what outlives the company.
contract ReadersTest is CompanyPlans {
    address internal author = address(0xA07);
    bytes32 internal constant SALT = bytes32("of the company");

    function setUp() public {
        setUpPlans();
    }

    function opening(Chelek x, address to, uint8 months) internal returns (Chelek.Call[] memory l) {
        uint256 all = 5e6 * uint256(months);
        c.mint(x.wallet(), all);
        l = new Chelek.Call[](3);
        l[0] = Chelek.Call(x.wallet(), 0, abi.encodeCall(ChelekWallet.pay, (address(c), address(x), all)));
        l[1] = Chelek.Call(address(c), 0, abi.encodeCall(c.approve, (address(m), all)));
        l[2] = Chelek.Call(address(m), 0, abi.encodeCall(m.open, (SALT, to, 5e6, months)));
    }

    function idFor(Chelek x) internal pure returns (bytes32) {
        return keccak256(abi.encode(address(x), SALT));
    }

    function opens(Chelek x, address to, uint8 months) internal returns (bytes32 id) {
        passed(x, A, opening(x, to, months));
        id = idFor(x);
        assertFalse(ended(id));
    }

    /// Posted by `who` with a window of its own: six weeks of office hours, and as long again to execute.
    function postSlow(Chelek x, address who, Chelek.Call[] memory calls) internal returns (uint256 id) {
        vm.prank(who);
        id = x.propose(6 * 40 hours, calls, address(0), 0, noIssue(), 0);
    }

    /// No holder and no manager ends it, only a proposal; while that waits the author still
    /// comes, once a month as ever, and after it never again.
    function test_a_company_ends_its_own_plan_by_a_proposal() public {
        bytes32 id = opens(co, author, 12);
        assertEq(c.balanceOf(author), 5e6);
        endsNothing(A, id, author);
        endsNothing(co.wallet(), id, author);
        uint256 p = postSlow(co, C, oneCall(address(m), abi.encodeCall(m.cancel, (one(id)))));
        (,,, uint256 deadline,,,,,,,) = co.proposalOf(p);
        vm.warp(vm.getBlockTimestamp() + 32 days);
        assertLt(vm.getBlockTimestamp(), deadline); // the window is still open
        takes(author, id, author);
        warpPast(co, p);
        co.executeProposal(p);
        assertTrue(ended(id));
        later();
        vm.prank(author);
        assertEq(m.charge(one(id)), 0);
        assertEq(c.balanceOf(author), 10e6);
        assertEq(c.balanceOf(address(co)), 50e6);
    }

    /// All seats together end it at once, in the block they agree in.
    function test_unanimity_ends_it_in_one_block() public {
        bytes32 id = opens(co, author, 12);
        uint256 p = post(co, A, oneCall(address(m), abi.encodeCall(m.cancel, (one(id)))));
        address[3] memory l = [A, B, C];
        for (uint256 i; i < 3; i++) {
            vm.prank(l[i]);
            co.affirm(p);
        }
        co.executeProposal(p);
        assertTrue(ended(id));
    }

    /// What waits at the company's own address for the coming months is anyone's to send on to
    /// the ledger: the author then finds the wallet short, and the plan is as it was.
    function test_anyone_sends_the_companys_coin_home_and_the_month_is_missed() public {
        bytes32 id = opens(co, author, 12);
        later();
        vm.prank(address(0xFEED));
        co.rescue(address(c));
        assertEq(c.balanceOf(led), 55e6);
        vm.prank(author);
        assertEq(m.charge(one(id)), 0);
        assertFalse(ended(id));
        c.mint(address(co), 5e6);
        takes(author, id, author);
    }

    /// After naming a successor the company ends nothing: the author comes until the last month
    /// agreed or until the coin is sent home, and no further.
    function test_a_company_with_a_successor_cannot_end_what_it_pays() public {
        bytes32 id = opens(co, author, 4);
        passed(co, A, oneCall(address(co), abi.encodeCall(co.setSuccessor, (address(0x5CC)))));
        vm.prank(A);
        vm.expectRevert(Chelek.Closed.selector);
        co.propose(0, oneCall(address(m), abi.encodeCall(m.cancel, (one(id)))), address(0), 0, noIssue(), 0);
        later();
        takes(author, id, author);
        co.rescue(address(c));
        later();
        vm.prank(author);
        assertEq(m.charge(one(id)), 0);
        c.mint(address(co), 100e6);
        vm.warp(vm.getBlockTimestamp() + 200 days);
        vm.prank(author);
        assertEq(m.charge(one(id)), 0);
        assertEq(c.balanceOf(author), 10e6);
    }

    /// The month a proposal is executed in is the first: whoever executes picks it inside the
    /// proposal's time, and the number of months stays what was voted.
    function test_whoever_executes_picks_the_first_month_and_not_how_many() public {
        uint256 p = postSlow(co, A, opening(co, author, 3));
        warpPast(co, p);
        vm.warp(vm.getBlockTimestamp() + 20 days);
        vm.prank(author);
        co.executeProposal(p);
        bytes32 id = idFor(co);
        uint256 got = 5e6;
        for (uint256 i; i < 200; i++) {
            vm.warp(vm.getBlockTimestamp() + 1 days);
            vm.prank(author);
            got += m.charge(one(id));
        }
        assertEq(got, 15e6);
        assertEq(c.balanceOf(author), 15e6);
        assertEq(c.balanceOf(address(co)), 0);
    }

    /// The company's wallet may allow Monthly what it likes: no plan is ever the wallet's.
    function test_an_allowance_of_the_wallet_is_never_drawn() public {
        c.mint(co.wallet(), 100e6);
        passed(co, A, oneCall(co.wallet(), abi.encodeCall(ChelekWallet.allow, (address(c), address(m), 100e6))));
        passed(co, A, oneCall(address(m), abi.encodeCall(m.open, (SALT, author, 5e6, 12))), true);
        assertEq(c.balanceOf(co.wallet()), 100e6);
        assertEq(c.balanceOf(author), 0);
    }

    /// Two companies, each the other's reader: each ends its own plan alone, and all that was
    /// opened for it, and neither round touches the other's.
    function test_two_companies_pay_each_other() public {
        CharterValues memory u = defaultCharter();
        u.charterHash = keccak256("the other company");
        u.holders[2].holder = address(0xD0D0);
        Chelek other = foundCompany(u);
        address led2 = other.ledger();
        bytes32 mine = opens(co, led2, 12);
        bytes32 theirs = opens(other, led, 12);
        later();
        takesNothing(C, mine);
        takes(address(0xD0D0), mine, led2);
        takesNothing(address(0xD0D0), theirs);
        takes(C, theirs, led);
        passed(co, A, oneCall(address(m), abi.encodeCall(m.cancelAll, (led))));
        assertTrue(ended(theirs));
        assertFalse(ended(mine));
        passed(co, A, oneCall(address(m), abi.encodeCall(m.cancel, (one(mine)))));
        assertTrue(ended(mine));
        assertEq(m.rounds(led2), 0);
    }

    /// A company that pays its own ledger brings its coin home and nowhere else.
    function test_a_company_that_pays_its_own_ledger() public {
        bytes32 id = opens(co, led, 2);
        later();
        takes(C, id, led);
        assertEq(c.balanceOf(led), 10e6);
        assertEq(c.balanceOf(address(co)), 0);
    }

    /// As `passed`, the execution failing.
    function passed(Chelek x, address who, Chelek.Call[] memory calls, bool) internal {
        uint256 id = post(x, who, calls);
        warpPast(x, id);
        vm.expectRevert();
        x.executeProposal(id);
    }
}
