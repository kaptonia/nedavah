// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatCoin} from "./support/FiatCoin.sol";

/// A payee that is its own company and answers in the way it is told to.
contract Payee {
    uint256 public kind; Monthly m; bytes32[] ids;
    function be(uint256 k) external { kind = k; }
    function aim(Monthly m_, bytes32 id) external { m = m_; ids.push(id); }
    function company() external returns (address) {
        uint256 k = kind;
        if (k == 1) big(); if (k == 2) assembly { invalid() } if (k == 3) spin();
        if (k == 4) assembly { mstore(0, or(address(), shl(160, 1))) return(0, 32) }
        if (k == 5) assembly { mstore(0, address()) return(0, 33) }
        if (k == 6) { m.charge(ids); } if (k == 7) { m.cancel(ids); } if (k == 8) { m.cancelAll(address(this)); }
        return address(this);
    }
    function holds(address) external returns (bool) {
        uint256 k = kind;
        if (k == 9) big(); if (k == 10) assembly { invalid() } if (k == 11) spin();
        if (k == 12) assembly { mstore(0, 2) return(0, 32) }
        if (k == 13) assembly { mstore(0, 1) return(0, 31) }
        if (k == 14) return false;
        if (k == 15) return gasleft() % 2 == 1;
        if (k == 16) { m.charge(ids); } if (k == 17) { m.cancelAll(address(this)); }
        return k < 9;
    }
    function managerOf(address) external view { if (kind == 18) assembly { mstore(0, 1) return(0, 127) } if (kind == 19) assembly { mstore(0, 1) return(0, 128) } assembly { return(0, 0) } }
    function big() internal pure { assembly { return(0, 2000000) } }
    function spin() internal view { uint256 x; while (gasleft() > 200) x++; }
    function go(address at, bytes calldata d) external returns (bool ok) { (ok,) = at.call(d); }
}

contract MonthlyPayeeTest is Test {
    FiatLogic c; Monthly m; Payee bad; address reader = address(0x4EAD); address other = address(0x4EAE); address good = address(0x600D);
    uint256 constant T0 = 1798434000; bytes32 id; bytes32 fine;
    function setUp() public {
        vm.warp(T0); c = FiatLogic(address(new FiatCoin(address(new FiatLogic())))); m = new Monthly(IERC20(address(c))); bad = new Payee();
        address[2] memory r = [reader, other]; for (uint256 i; i < 2; i++) { c.mint(r[i], 1e12); vm.prank(r[i]); c.approve(address(m), type(uint256).max); }
        vm.prank(reader); id = m.open(0, address(bad), 5e6, 12); vm.prank(other); fine = m.open(0, good, 7e6, 12); bad.aim(m, id); vm.warp(T0 + 30 days);
    }
    function one(bytes32 x) internal pure returns (bytes32[] memory l) { l = new bytes32[](1); l[0] = x; }

    /// Whatever the payee answers, whoever comes: the month goes to the payee once or stays with the
    /// reader, no other plan moves, and the reader ends it.
    function testFuzz_whatever_the_payee_answers(uint8 k, address who, uint32 gas_) public {
        vm.assume(who != address(bad) && who != reader && who != other && who != good && who != address(0)); bad.be(k % 20); uint256 had = c.balanceOf(reader); uint256 g = bound(gas_, 30_000, 12e6);
        vm.prank(who); (bool ok,) = address(m).call{gas: g}(abi.encodeCall(m.charge, (one(id))));
        uint256 went = had - c.balanceOf(reader); assertTrue(went == 0 || (ok && went == 5e6)); assertEq(c.balanceOf(address(bad)), 5e6 + went); assertEq(c.balanceOf(who), 0); assertEq(c.balanceOf(address(m)), 0); assertEq(c.balanceOf(other), 1e12 - 7e6);
        vm.prank(address(bad)); assertEq(m.charge(one(id)), 5e6 - went);
        vm.prank(reader); m.cancel{gas: 60_000}(one(id)); vm.warp(T0 + 60 days); vm.prank(address(bad)); assertEq(m.charge(one(id)), 0); vm.prank(good); assertEq(m.charge(one(fine)), 7e6);
    }
    /// Which of the answers name a company's person, and that no other does.
    function test_only_exact_answers_admit() public {
        for (uint256 k; k < 20; k++) { if (k == 15) continue; uint256 s = vm.snapshotState(); bad.be(k); vm.prank(address(0xBEEF)); (bool ok,) = address(m).call{gas: 12e6}(abi.encodeCall(m.charge, (one(id)))); assertEq(ok, k == 0 || k == 19, vm.toString(k)); vm.revertToState(s); }
    }
    /// The reader's word reaches the plan without a question to anyone, on little gas.
    function test_the_reader_ends_it_whatever_the_payee_and_the_coin_do() public {
        vm.expectCall(address(bad), abi.encodeCall(Payee.company, ()), 0);
        for (uint256 k; k < 20; k++) { uint256 s = vm.snapshotState(); bad.be(k); c.pause(true); c.list(reader, true); vm.prank(reader); m.cancel{gas: 60_000}(one(id)); (,,,, uint24 end,,) = m.plans(id); assertEq(end, 0); vm.revertToState(s); }
    }
    /// A payee of its own making has no say over the plans of another.
    function testFuzz_no_say_over_another_payee(uint8 k) public {
        bad.be(k % 20); bytes32[] memory l = new bytes32[](2); l[0] = id; l[1] = fine;
        assertFalse(bad.go(address(m), abi.encodeCall(m.cancel, (l)))); assertFalse(bad.go(address(m), abi.encodeCall(m.charge, (l)))); assertFalse(bad.go(address(m), abi.encodeCall(m.cancelAll, (good))));
        vm.prank(good); assertEq(m.charge(one(fine)), 7e6); assertEq(m.rounds(good), 0);
    }
    /// A ledger that names another company lets that company's people bring it money and gains nothing over it.
    function test_naming_another_company_gives_nothing_over_it() public {
        Payee firm = new Payee(); Pointer led = new Pointer(address(firm)); Pointer liar = new Pointer(address(firm)); vm.prank(reader); bytes32 a = m.open(bytes32(uint256(5)), address(led), 1e6, 12); vm.prank(reader); bytes32 b = m.open(bytes32(uint256(6)), address(liar), 1e6, 12); vm.warp(T0 + 60 days);
        firm.be(14); vm.startPrank(address(liar)); vm.expectRevert(Monthly.NotAllowed.selector); m.cancelAll(address(led)); vm.expectRevert(Monthly.NotAllowed.selector); m.charge(one(a)); vm.expectRevert(Monthly.NotAllowed.selector); m.cancel(one(a)); vm.stopPrank(); firm.be(0);
        bytes32[] memory l = new bytes32[](2); l[0] = a; l[1] = b; vm.prank(address(0xBEEF)); assertEq(m.charge(l), 2e6); assertEq(c.balanceOf(address(led)), 2e6); assertEq(c.balanceOf(address(liar)), 2e6);
    }
}
contract Pointer { address public company; constructor(address c) { company = c; } }
