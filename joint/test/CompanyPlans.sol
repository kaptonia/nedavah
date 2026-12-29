// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {ChelekBase} from "./ChelekBase.sol";
import {Chelek} from "../src/Chelek.sol";
import {IMonthly, RealCoin} from "./Real.t.sol";
import {MONTHLY_BUILD} from "./Where.sol";

interface IPlans {
    function plans(bytes32 id) external view returns (address, uint96, address, uint24 last, uint24 end, uint40 at, uint8 round);
}

/// A founded company of the standard, Monthly from its own build, a coin and a reader:
/// what the tests of a company as payee start from.
abstract contract CompanyPlans is ChelekBase {
    Chelek internal co; // A 10, B 6, C 4
    IMonthly internal m;
    RealCoin internal c;
    address internal led;
    address internal reader = address(0x4EAD);
    uint256 private _salt;

    function setUpPlans() internal {
        setUpBase();
        vm.chainId(1);
        co = foundDefault();
        led = co.ledger();
        c = new RealCoin();
        bytes memory code = abi.encodePacked(vm.getCode(MONTHLY_BUILD), abi.encode(address(c)));
        address a;
        assembly { a := create(0, add(code, 32), mload(code)) }
        require(a.code.length != 0, "no code");
        m = IMonthly(a);
        c.mint(reader, 1e12);
        vm.prank(reader);
        c.approve(address(m), type(uint256).max);
    }

    function plan(address to) internal returns (bytes32 id) {
        vm.prank(reader);
        id = m.open(bytes32(++_salt), to, 5e6, 12);
    }

    function one(bytes32 id) internal pure returns (bytes32[] memory l) {
        l = new bytes32[](1);
        l[0] = id;
    }

    function later() internal {
        vm.warp(vm.getBlockTimestamp() + 40 days);
    }

    function takes(address who, bytes32 id, address to) internal {
        uint256 had = c.balanceOf(to);
        uint256 own = c.balanceOf(who);
        vm.prank(who);
        assertEq(m.charge(one(id)), 5e6);
        assertEq(c.balanceOf(to) - had, 5e6);
        if (who != to) assertEq(c.balanceOf(who), own);
        assertEq(c.balanceOf(address(m)), 0);
    }

    function takesNothing(address who, bytes32 id) internal {
        vm.prank(who);
        vm.expectRevert(IMonthly.NotAllowed.selector);
        m.charge(one(id));
    }

    function endsNothing(address who, bytes32 id, address to) internal {
        vm.startPrank(who);
        vm.expectRevert(IMonthly.NotAllowed.selector);
        m.cancel(one(id));
        vm.expectRevert(IMonthly.NotAllowed.selector);
        m.cancelAll(to);
        vm.stopPrank();
    }

    function ended(bytes32 id) internal view returns (bool) {
        (,, address to,, uint24 end,, uint8 round) = IPlans(address(m)).plans(id);
        return end == 0 || round != m.rounds(to);
    }

    /// Posted by `who`, affirmed by A and B, executed at its deadline by nobody in particular.
    function passed(Chelek x, address who, Chelek.Call[] memory calls) internal {
        uint256 id = post(x, who, calls);
        vm.prank(A);
        x.affirm(id);
        vm.prank(B);
        x.affirm(id);
        warpPast(x, id);
        vm.prank(address(0xFEED));
        x.executeProposal(id);
    }

    function appoint(address who) internal {
        string[] memory tags = new string[](1);
        tags[0] = "nedavah";
        passed(co, A, oneCall(address(co), abi.encodeCall(co.appoint, (who, tags))));
    }
}
