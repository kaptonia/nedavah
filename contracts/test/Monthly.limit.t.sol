// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatProxy} from "./FiatLike.sol";

/// How many plans one transaction can take under the limit of gas a transaction may ask for on
/// Ethereum (EIP-7825). The plans stand before the test begins, so that every word written is written
/// at the price of a word that was there before.
contract MonthlyLimitTest is Test {
    uint256 constant LIMIT = 1 << 24;
    uint256 constant MANY = 700;
    FiatLogic c;
    Monthly m;
    address to = address(0xB0B);
    bytes32[] ids;

    function setUp() public {
        vm.warp(1798434000);
        c = FiatLogic(address(new FiatProxy()));
        m = new Monthly(IERC20(address(c)));
        for (uint256 i; i < MANY; i++) {
            address r = address(uint160(uint256(keccak256(abi.encode(i)))));
            c.mint(r, 1e9);
            vm.startPrank(r);
            c.approve(address(m), 1e9);
            ids.push(m.open(0, to, 5e6, 12));
            vm.stopPrank();
        }
        vm.warp(1798434000 + 28 days);
    }
    function first(uint256 n) internal view returns (bytes32[] memory l) { l = new bytes32[](n); for (uint256 i; i < n; i++) l[i] = ids[i]; }
    /// What a transaction pays before the first instruction, every byte of a name counted as not zero.
    function ahead(uint256 n) internal pure returns (uint256) { return 21_000 + 16 * (68 + 32 * n); }
    function visit(uint256 n, uint256 room) internal returns (bool ok, uint256 used, uint256 taken) {
        bytes memory d = abi.encodeCall(m.charge, (first(n)));
        uint256 s = vm.snapshotState();
        vm.cool(address(m));
        vm.cool(address(c));
        vm.prank(to);
        uint256 g = gasleft();
        bytes memory out;
        (ok, out) = address(m).call{gas: room}(d);
        used = g - gasleft();
        if (ok) taken = abi.decode(out, (uint256));
        vm.revertToState(s);
    }
    function test_what_fits_into_one_transaction() public {
        (, uint256 a,) = visit(100, 40e6);
        (, uint256 b,) = visit(300, 40e6);
        uint256 each = (b - a) / 200;
        emit log_named_uint("gas for each plan", each);
        uint256 lo = 1;
        uint256 hi = MANY;
        while (lo < hi) {
            uint256 n = (lo + hi + 1) / 2;
            (bool ok,, uint256 taken) = visit(n, LIMIT - ahead(n));
            if (ok && taken == n * 5e6) lo = n; else hi = n - 1;
        }
        emit log_named_uint("plans in one transaction", lo);
        assertGt(lo, 300);
        assertLt(lo, MANY);
        // one too many undoes the whole visit: nobody is marked for want of gas
        for (uint256 n = lo + 1; n <= lo + 3; n++) { (bool ok,,) = visit(n, LIMIT - ahead(n)); assertFalse(ok); }
        // and in two visits all of them are taken
        vm.startPrank(to);
        uint256 got = m.charge(first(lo));
        got += m.charge(ids);
        assertEq(got, MANY * 5e6);
    }
}
