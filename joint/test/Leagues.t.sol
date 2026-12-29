// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {CompanyPlans} from "./CompanyPlans.sol";
import {IMonthly} from "./Real.t.sol";
import {Chelek} from "../src/Chelek.sol";
import {Borrower} from "./Namesake.t.sol";

/// Any order of acts by any hands, of people who each have several parts: readers who hold
/// seats, companies that hold seats of one another, a wallet, a payee that names a company it is
/// not. Before every act its outcome is said from the registries alone, and kept to afterwards.
contract LeaguesTest is CompanyPlans {
    uint256 internal constant N = 7;
    address[N] internal who; // A, B, C, D, a second company, the first company, the borrower
    address[4] internal to; // the first ledger, the second ledger, the borrower, D's wallet
    address[4] internal firm;
    Chelek internal up;

    struct Said { address payer; uint8 to; uint256 last; uint256 end; uint256 at; bool over; uint256 paid; uint256 months; }
    Said[] internal said;
    bytes32[] internal ids;

    function setUp() public {
        setUpPlans();
        address D = address(0xD0D0);
        CharterValues memory u = defaultCharter();
        u.charterHash = keccak256("another table");
        u.seats = 10;
        u.holders = new Chelek.Holder[](2);
        u.holders[0] = Chelek.Holder(D, 6);
        u.holders[1] = Chelek.Holder(C, 4);
        up = foundCompany(u);
        appoint(D); // manages the first, holds seats of the second
        vm.prank(A);
        co.transferSeats(address(up), 2);
        vm.prank(D);
        up.transferSeats(address(co), 2);
        Borrower f = new Borrower(address(co));
        who = [A, B, C, D, address(up), address(co), address(f)];
        to = [led, up.ledger(), address(f), D];
        firm = [address(co), address(up), address(co), address(0)];
        for (uint256 i; i < N; i++) {
            c.mint(who[i], 1e12);
            vm.prank(who[i]);
            c.approve(address(m), type(uint256).max);
        }
    }

    function month() internal view returns (uint256) {
        (bool ok, bytes memory out) = address(m).staticcall(abi.encodeWithSignature("monthOf(uint256)", vm.getBlockTimestamp()));
        require(ok);
        return abi.decode(out, (uint256));
    }

    function comes(address x, uint256 t) internal view returns (bool) {
        if (x == to[t]) return true;
        if (firm[t] == address(0)) return false;
        (bool active,,) = Chelek(firm[t]).managerOf(x);
        return active || Chelek(firm[t]).seatsOf(x) != 0;
    }

    function ends(address x, uint256 t) internal view returns (bool) {
        return x == to[t] || x == firm[t];
    }

    function opens(address x, uint256 r) internal {
        uint256 t = r % 4;
        uint256 months = 1 + (r >> 8) % 12;
        vm.prank(x);
        if (x == to[t]) {
            vm.expectRevert();
            m.open(bytes32(ids.length), to[t], 5e6, uint8(months));
            return;
        }
        ids.push(m.open(bytes32(ids.length), to[t], 5e6, uint8(months)));
        said.push(Said(x, uint8(t), month(), month() + months - 1, vm.getBlockTimestamp(), false, 5e6, months));
    }

    function some(uint256 r) internal view returns (bytes32[] memory l, uint256[] memory k) {
        k = new uint256[](1 + r % 5);
        l = new bytes32[](k.length);
        for (uint256 i; i < k.length; i++) {
            k[i] = (r >> (8 + 16 * i)) % ids.length;
            l[i] = ids[k[i]];
        }
    }

    function charges(address x, uint256 r) internal {
        (bytes32[] memory l, uint256[] memory k) = some(r);
        bool all = true;
        for (uint256 i; i < k.length; i++) all = all && comes(x, said[k[i]].to);
        uint256[4] memory had;
        for (uint256 t; t < 4; t++) had[t] = c.balanceOf(to[t]);
        uint256 total;
        if (all) {
            for (uint256 i; i < k.length; i++) {
                Said storage s = said[k[i]];
                if (s.over || month() <= s.last || month() > s.end || vm.getBlockTimestamp() < s.at + 21 days) continue;
                (s.last, s.at) = (month(), vm.getBlockTimestamp());
                s.paid += 5e6;
                total += 5e6;
                for (uint256 t; t < 4; t++) if (to[t] == s.payer) had[t] -= 5e6;
                had[s.to] += 5e6;
            }
        }
        vm.prank(x);
        if (!all) vm.expectRevert(IMonthly.NotAllowed.selector);
        uint256 got = m.charge(l);
        if (all) assertEq(got, total);
        for (uint256 t; t < 4; t++) assertEq(c.balanceOf(to[t]), had[t]);
    }

    function cancels(address x, uint256 r) internal {
        (bytes32[] memory l, uint256[] memory k) = some(r);
        bool all = true;
        for (uint256 i; i < k.length; i++) all = all && (x == said[k[i]].payer || ends(x, said[k[i]].to));
        vm.prank(x);
        if (!all) vm.expectRevert(IMonthly.NotAllowed.selector);
        m.cancel(l);
        if (all) for (uint256 i; i < k.length; i++) said[k[i]].over = true;
    }

    function endsAll(address x, uint256 t) internal {
        bool may = ends(x, t);
        vm.prank(x);
        if (!may) vm.expectRevert(IMonthly.NotAllowed.selector);
        m.cancelAll(to[t]);
        if (may) for (uint256 i; i < said.length; i++) if (said[i].to == t) said[i].over = true;
    }

    /// Seats change hands, and the manager is dismissed, where the registry lets them.
    function moves(address x, uint256 r) internal {
        Chelek at = r % 2 == 0 ? co : up;
        vm.prank(x);
        if ((r >> 8) % 8 == 0) try at.dismiss(who[3]) {} catch {}
        else try at.transferSeats(who[(r >> 16) % N], 1 + (r >> 24) % 6) {} catch {}
    }

    function testFuzz_any_order_of_acts_by_any_hands(uint256[24] calldata seeds) public {
        for (uint256 i; i < 4; i++) opens(who[i], uint256(keccak256(abi.encode(seeds[i], "first"))));
        if (ids.length == 0) return;
        for (uint256 i; i < seeds.length; i++) {
            uint256 r = uint256(keccak256(abi.encode(seeds[i], i)));
            address x = who[(r >> 240) % N];
            uint256 k = (r >> 232) % 16;
            if (k < 7) charges(x, r);
            else if (k < 9) opens(x, r);
            else if (k < 10) cancels(x, r);
            else if (k < 11) { if ((r >> 200) % 4 == 0) endsAll(x, r % 4); }
            else if (k < 13) moves(x, r);
            else vm.warp(vm.getBlockTimestamp() + (r >> 128) % 35 days);
        }
        for (uint256 i; i < said.length; i++) {
            Said storage s = said[i];
            assertLe(s.paid, 5e6 * s.months);
            assertEq(ended(ids[i]), s.over);
        }
        assertEq(c.balanceOf(address(m)), 0);
    }
}
