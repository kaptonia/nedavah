// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatCoin} from "./support/FiatCoin.sol";

contract Office {
    mapping(address => bool) public holds;
    mapping(address => bool) manages;
    function seat(address a) external { holds[a] = true; }
    function manage(address a) external { manages[a] = true; }
    function managerOf(address a) external view returns (bool, uint32, string[] memory tags) { return (manages[a], 1, tags); }
}
contract OfficeLedger {
    address public immutable company;
    constructor(address c) { company = c; }
}
/// Burns whatever gas it is given, in the answer named.
contract Glutton {
    uint256 public where;
    constructor(uint256 w) { where = w; }
    function company() external view returns (address) { if (where == 0) assembly { invalid() } return address(this); }
    function holds(address) external view returns (bool) { if (where == 1) assembly { invalid() } return true; }
    function managerOf(address) external pure returns (bool, uint32, string[] memory tags) { return (true, 1, tags); }
}

/// What a visit costs the one who comes: the same for each plan however many are named, asked of
/// the company once for a whole list, and with no call at all where the payee comes itself.
contract MonthlyCostTest is Test {
    FiatLogic c;
    Monthly m;
    address constant HOLDER = address(0x5EA1);
    address constant MANAGER = address(0x5EA2);

    function setUp() public {
        vm.warp(1798434000);
        c = FiatLogic(address(new FiatCoin(address(new FiatLogic()))));
        m = new Monthly(IERC20(address(c)));
    }
    function plans(address to, uint256 n) internal returns (bytes32[] memory l) {
        l = new bytes32[](n);
        vm.warp(1798434000);
        for (uint256 i; i < n; i++) {
            address r = address(uint160(uint256(keccak256(abi.encode(to, n, i)))));
            c.mint(r, 1e9); c.set(r, address(m), 1e9);
            vm.prank(r); l[i] = m.open(0, to, 5e6, 12);
        }
        vm.warp(1798434000 + 28 days);
    }
    /// Gas of one visit with every word cold, without the 21000 and the calldata of a transaction.
    function visit(address by, address to, uint256 n, address extra) internal returns (uint256 used) {
        bytes32[] memory l = plans(to, n);
        vm.cool(address(m)); vm.cool(address(c)); vm.cool(to); if (extra != address(0)) vm.cool(extra);
        vm.prank(by); uint256 g = gasleft(); uint256 taken = m.charge(l); used = g - gasleft();
        assertEq(taken, 5e6 * n);
    }
    function test_each_plan_costs_the_same_in_a_long_list() public {
        uint256[4] memory n = [uint256(1), 10, 100, 500]; uint256[4] memory each;
        for (uint256 i; i < 4; i++) { each[i] = visit(address(uint160(0xB000 + i)), address(uint160(0xB000 + i)), n[i], address(0)) / n[i]; emit log_named_uint(string.concat("gas for each of ", vm.toString(n[i])), each[i]); }
        assertLt(each[1], each[0]); assertLt(each[2], each[1]);
        // memory does not run away: five hundred cost no more for each than a hundred
        assertLe(each[3], each[2] + 200);
    }
    function test_a_company_is_asked_once_for_a_list() public {
        uint256 one = visit(address(0xB0B), address(0xB0B), 1, address(0)); uint256 many = visit(address(0xB0C), address(0xB0C), 50, address(0));
        Office o = new Office(); o.seat(HOLDER); o.manage(MANAGER);
        uint256 holder = visit(HOLDER, address(new OfficeLedger(address(o))), 1, address(o)); uint256 holderMany = visit(HOLDER, address(new OfficeLedger(address(o))), 50, address(o));
        uint256 manager = visit(MANAGER, address(new OfficeLedger(address(o))), 1, address(o));
        emit log_named_uint("payee itself, one", one); emit log_named_uint("a holder adds", holder - one); emit log_named_uint("a holder adds to fifty", holderMany - many); emit log_named_uint("a manager adds", manager - one);
        assertApproxEqAbs(holderMany - many, holder - one, 500); assertGt(manager, holder);
    }
    /// The worst answers cost only the one who comes in the payee's stead: the payee itself asks nobody,
    /// and the reader leaves for the usual gas.
    function test_an_answer_that_eats_the_gas_is_paid_by_who_comes() public {
        for (uint256 w; w < 2; w++) {
            address to = address(new Glutton(w)); bytes32[] memory l = plans(to, 1);
            uint256 s = vm.snapshotState(); vm.prank(HOLDER); uint256 g = gasleft(); (bool ok,) = address(m).call{gas: 30e6}(abi.encodeCall(m.charge, (l))); uint256 used = g - gasleft();
            emit log_named_uint(ok ? "taken for" : "refused for", used); assertGt(used, 29e6); assertEq(ok, w == 1);
            vm.revertToState(s); vm.prank(to); assertEq(m.charge{gas: 200_000}(l), 5e6);
            (address reader,,,,,,) = m.plans(l[0]); vm.prank(reader); m.cancel{gas: 40_000}(l);
        }
    }
}
