// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {CompanyPlans, IPlans} from "./CompanyPlans.sol";
import {GaleedSuccessionBook} from "./GaleedSuccessionBook.sol";
import {IMonthly} from "./Real.t.sol";
import {Chelek} from "../src/Chelek.sol";
import {ChelekWallet} from "../src/ChelekWallet.sol";
import {ChelekBook} from "../src/ChelekBook.sol";

/// Seats on their way: on the book's hold, sold in this block, standing under a contract of the
/// standard. Whoever the registry names takes, one hand at a time, and no contract that holds a
/// seat can be made to speak to Monthly by somebody else.
contract SeatsTest is CompanyPlans {
    GaleedSuccessionBook internal keys = GaleedSuccessionBook(0x3dB7c505dd25361F1A66f6c5Bd96b48df27f668c);
    ChelekBook internal books;
    ChelekBook internal book;
    address internal D = address(0xD0D0);
    uint256 internal constant SIGNER = 0x51;

    function setUp() public {
        vm.etch(address(keys), address(new GaleedSuccessionBook()).code);
        setUpPlans();
        books = ChelekBook(deployThrough(keccak256("chelek/1/book"), type(ChelekBook).creationCode));
        book = ChelekBook(books.open(address(co)));
        bind(co, D, address(0xFD0D0));
        c.mint(D, 1e9);
    }

    function holdAll(address who, bytes32 deal, uint256 until) internal returns (uint256 f) {
        uint256 n = co.seatsOf(who);
        address[] memory s = new address[](1);
        s[0] = vm.addr(SIGNER);
        vm.startPrank(who);
        co.approveSeats(address(book), n);
        f = book.freeze(deal, D, n, s, until);
        vm.stopPrank();
    }

    function receipt(bytes32 deal) internal view returns (bytes[] memory l) {
        (uint8 v, bytes32 r, bytes32 s) = vm.sign(SIGNER, book.receiptDigest(deal));
        l = new bytes[](1);
        l[0] = abi.encodePacked(r, s, v);
    }

    /// Seats on hold are still the seller's; in the block of the receipt they are the buyer's.
    function test_seats_on_hold_take_for_the_seller_until_they_move() public {
        bytes32 id = plan(led);
        uint256 f = holdAll(C, "a deal", vm.getBlockTimestamp() + 90 days);
        later();
        takesNothing(D, id);
        takesNothing(address(book), id);
        takes(C, id, led);
        later();
        book.release(f, receipt("a deal"));
        takesNothing(C, id);
        takes(D, id, led);
        endsNothing(D, id, led);
    }

    /// Sold for money at once: in that block the buyer takes and the seller does not.
    function test_a_sale_changes_who_takes_in_its_own_block() public {
        bytes32 id = plan(led);
        vm.startPrank(D);
        c.approve(address(book), 400);
        uint256 b = book.bid(address(c), 100, 4, D, vm.getBlockTimestamp() + 90 days, 0);
        vm.stopPrank();
        later();
        uint256[] memory l = new uint256[](1);
        l[0] = b;
        vm.startPrank(C);
        co.approveSeats(address(book), 4);
        book.sell(address(c), 4, 100, new address[](0), l, C);
        vm.stopPrank();
        takesNothing(C, id);
        takes(D, id, led);
    }

    /// A holder whose key (retired once the record is handed on) left every seat on hold: until
    /// the hold ends the new key can neither gather nor take, and only the retired one does.
    function test_a_hold_keeps_the_seats_under_the_former_key() public {
        bytes32 id = plan(led);
        address C2 = address(0xCA112);
        uint256 until = vm.getBlockTimestamp() + 80 days;
        uint256 f = holdAll(C, "a deal", until);
        vm.prank(C);
        keys.declare(C2);
        later();
        takesNothing(C2, id); // named and not acceded: C is current
        takes(C, id, led);
        vm.prank(C2);
        keys.accede(C); // from here C is retired
        vm.prank(C2);
        vm.expectRevert(Chelek.BadSeats.selector);
        co.transferSeatsFrom(C, C2, 4);
        vm.warp(until + 1);
        takesNothing(C2, id);
        takes(C, id, led);
        endsNothing(C, id, led);
        assertEq(c.balanceOf(C), 0);
        book.thaw(f);
        vm.prank(C2);
        co.transferSeatsFrom(C, C2, 4);
        later();
        takesNothing(C, id);
        takes(C2, id, led);
        co.withdrawFor(C, address(c));
        co.withdrawFor(C2, address(c));
        assertEq(c.balanceOf(C), 0); // the former key is paid nothing
        assertGt(c.balanceOf(C2), 0);
    }

    /// Everything the contracts of a company let others make them call, aimed at Monthly.
    function test_no_contract_of_the_standard_is_made_to_speak_to_monthly() public {
        bytes32 id = plan(led);
        CharterValues memory u = defaultCharter();
        u.charterHash = keccak256("a table above");
        Chelek up = foundCompany(u);
        address upWallet = up.wallet();
        address upLedger = up.ledger();
        vm.startPrank(A);
        co.transferSeats(address(book), 1);
        co.transferSeats(address(up), 1);
        co.transferSeats(upWallet, 1);
        co.transferSeats(upLedger, 1);
        vm.stopPrank();
        address[4] memory held = [address(book), address(up), upWallet, upLedger];
        for (uint256 i; i < 4; i++) assertTrue(co.holds(held[i]));
        later();
        bytes32 was = state(id);
        address x = address(m);
        address[] memory none = new address[](0);
        refused(address(up), abi.encodeCall(up.objectUpstream, (x, 0, none)));
        refused(address(up), abi.encodeCall(up.objectUpstream, (x, uint256(id), none)));
        refused(address(up), abi.encodeCall(up.rescue, (x)));
        refused(address(up), abi.encodeCall(up.book, (x)));
        refused(address(up), abi.encodeCall(up.withdraw, (x)));
        refused(address(up), abi.encodeCall(up.withdrawFor, (A, x)));
        refused(address(up), abi.encodeCall(up.withdrawUpTo, (A, x, 1)));
        refused(upWallet, abi.encodeCall(ChelekWallet.sweep, (x)));
        refused(upWallet, abi.encodeCall(ChelekWallet.allow, (x, x, 0)));
        refused(upWallet, abi.encodeCall(ChelekWallet.fund, (x)));
        refused(upWallet, abi.encodeCall(ChelekWallet.pay, (x, x, 0)));
        refused(upLedger, abi.encodeWithSignature("pay(address,address,uint256)", x, x, 0));
        refused(address(books), abi.encodeCall(books.open, (x)));
        refused(address(book), abi.encodeCall(book.bid, (x, 1, 1, A, type(uint256).max, 9)));
        refused(address(book), abi.encodeCall(book.subscribe, (x, 1, 1, A, type(uint256).max, 9)));
        assertEq(state(id), was);
        // the order of a passed proposal is refused as well, wherever it goes through a wallet
        uint256 p = post(up, A, oneCall(upWallet, abi.encodeCall(ChelekWallet.fund, (x))));
        warpPast(up, p);
        vm.expectRevert();
        up.executeProposal(p);
    }

    function state(bytes32 id) internal view returns (bytes32) {
        (bool ok, bytes memory all) = address(m).staticcall(abi.encodeCall(IPlans.plans, (id)));
        assertTrue(ok);
        return keccak256(abi.encode(all, m.rounds(led), c.balanceOf(led)));
    }

    function refused(address at, bytes memory data) internal {
        vm.prank(A);
        (bool ok,) = at.call(data);
        assertFalse(ok);
    }

    /// What a visit brings is shared by the seats at the booking: whoever comes, books and then
    /// parts with a seat keeps that month's share, and the buyer has the next. Nothing is lost.
    function test_when_a_month_is_taken_decides_whose_seats_share_it() public {
        bytes32 id = plan(led);
        co.book(address(c));
        later();
        takes(C, id, led);
        co.book(address(c));
        vm.prank(C);
        co.transferSeats(D, 4);
        later();
        takes(D, id, led);
        co.book(address(c));
        assertApproxEqAbs(co.attributed(C, address(c)), 2e6, 2); // two months of 5, four seats of twenty
        assertApproxEqAbs(co.attributed(D, address(c)), 1e6, 2);
        assertEq(co.owed(address(c)), 15e6);
    }
}
