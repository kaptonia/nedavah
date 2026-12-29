// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatCoin} from "./support/FiatCoin.sol";

/// Calldata written by hand: too wide, too short, too long, and lists that point where they like.
contract MonthlyDecodingTest is Test {
    FiatLogic c;
    Monthly m;
    uint256 constant PK = 0xA11CE;
    address reader;
    address to = address(0xB0B);
    uint256 constant T0 = 1798434000;

    function setUp() public {
        vm.warp(T0);
        c = FiatLogic(address(new FiatCoin(address(new FiatLogic()))));
        m = new Monthly(IERC20(address(c)));
        reader = vm.addr(PK);
        c.mint(reader, 1e12);
        vm.prank(reader);
        c.approve(address(m), type(uint256).max);
    }

    function by(address a, bytes memory d) internal returns (bool ok, bytes memory r) { vm.prank(a); (ok, r) = address(m).call(d); }

    function permitted(uint256 value) internal view returns (uint256[9] memory w) {
        (uint8 v, bytes32 r, bytes32 s) = vm.sign(PK, c.digest(reader, address(m), value, T0));
        w = [uint256(7), uint160(to), 5e6, 12, value, T0, v, uint256(r), uint256(s)];
    }

    /// Each of the nine words of an opening with a permission: a bit above its type refuses the call
    /// before the coin hears of it, and leaves no plan and no allowance.
    function testFuzz_no_word_of_an_opening_is_cut(uint8 which, uint8 bit) public {
        uint256[9] memory w = permitted(60e6);
        uint256[9] memory wide = [uint256(256), 160, 96, 8, 256, 256, 8, 256, 256];
        uint256 i = which % 9;
        vm.assume(wide[i] < 256);
        w[i] |= 1 << bound(bit, wide[i], 255);
        vm.expectCall(address(c), "", 0);
        (bool ok, bytes memory r) = by(reader, abi.encodePacked(m.openWithPermit.selector, w));
        assertFalse(ok);
        assertEq(r.length, 0);
        (address payer,,,,,,) = m.plans(m.idOf(reader, bytes32(uint256(7))));
        assertEq(payer, address(0));
    }

    /// Cut anywhere, an opening is refused; whole, or with more behind it, it is the same opening.
    function test_an_opening_is_whole_or_nothing() public {
        bytes memory d = abi.encodePacked(m.openWithPermit.selector, permitted(60e6));
        assertEq(d.length, 292);
        for (uint256 n; n < 292; n++) {
            bytes memory cut = new bytes(n);
            for (uint256 i; i < n; i++) cut[i] = d[i];
            (bool ok, bytes memory r) = by(reader, cut);
            assertFalse(ok);
            assertEq(r.length, 0);
        }
        uint256 s = vm.snapshotState();
        (bool whole, bytes memory one) = by(reader, d);
        vm.revertToState(s);
        (bool more, bytes memory two) = by(reader, bytes.concat(d, "and more"));
        assertTrue(whole && more);
        assertEq(one, two);
        assertEq(c.allowance(reader, address(m)), 55e6);
        // the longer writing names the same plan, so it does not open a second one
        (whole,) = by(reader, d);
        assertFalse(whole);
    }

    function plan() internal returns (bytes32 id) { vm.prank(reader); id = m.open(0, to, 5e6, 12); vm.warp(T0 + 28 days); }

    /// A list may stand anywhere behind its offset, on a word boundary or not: what is taken is what it names.
    function testFuzz_a_list_may_stand_anywhere(uint8 gap, bytes32 filler) public {
        bytes32 id = plan();
        bytes memory between = new bytes(gap);
        for (uint256 i; i < gap; i++) between[i] = filler[i % 32];
        (bool ok, bytes memory r) = by(to, abi.encodePacked(m.charge.selector, uint256(32) + gap, between, uint256(2), id, id));
        assertTrue(ok);
        assertEq(abi.decode(r, (uint256)), 5e6);
        assertEq(c.balanceOf(to), 10e6);
    }

    /// Lists that lap over their own head: the offset read as a length, a length read as a name.
    function test_a_list_over_its_own_head() public {
        plan();
        bool ok;
        // the offset points at itself and is the length, zero: nobody is named
        (ok,) = by(to, abi.encodePacked(m.charge.selector, uint256(0)));
        assertTrue(ok);
        // the offset is its own length and the words behind it are too few
        (ok,) = by(to, abi.encodePacked(m.charge.selector, uint256(1), uint256(0)));
        assertFalse(ok);
        // two lists in one: what names no plan is refused, for the payee and for the reader
        for (uint256 i; i < 2; i++) {
            (ok,) = by(i == 0 ? to : reader, abi.encodePacked(i == 0 ? m.charge.selector : m.cancel.selector, uint256(32), uint256(1), uint256(1)));
            assertFalse(ok);
        }
        assertEq(c.balanceOf(to), 5e6);
    }

    /// Offsets and lengths too great for the calldata are refused, whatever their sum wraps to.
    function testFuzz_no_list_reaches_past_the_end(uint256 offset, uint256 length, bool ends) public {
        bytes32 id = plan();
        if (offset % 3 == 0) offset = 32;
        else if (offset % 3 == 1) offset = type(uint256).max - offset % 100;
        if (length % 3 == 0) length = (length >> 8) % 4;
        else if (length % 3 == 1) length = (uint256(1) << (251 + (length >> 8) % 5)) + 1;
        bytes memory d = abi.encodePacked(ends ? m.cancel.selector : m.charge.selector, offset, length, id);
        (bool ok, bytes memory r) = by(to, d);
        bool good = offset == 32 && length < 2;
        // the only other lists that fit in these three words name nobody, or name no plan
        if (offset != 32 && ok) assertEq(c.balanceOf(to), 5e6);
        if (offset == 32) assertEq(ok, good);
        if (offset > 68) { assertFalse(ok); assertEq(r.length, 0); }
        assertEq(c.balanceOf(to), good && !ends && length == 1 ? 10e6 : 5e6);
    }

    /// No other selector is answered, and none with less than four bytes.
    function testFuzz_nothing_else_is_answered(bytes4 s, bytes calldata rest) public {
        bytes4[12] memory known = [bytes4(0xfda068cf), 0x92c6979e, 0xbdccc3f4, 0x97e8f717, 0xd66062ee, 0xc5104d25, 0x7f819629, 0xf8fe4493, 0x2bc175ab, 0xaa4f2653, 0x60b127eb, 0xfc0c546a];
        for (uint256 i; i < 12; i++) vm.assume(s != known[i]);
        (bool ok, bytes memory r) = by(to, abi.encodePacked(s, rest));
        assertFalse(ok);
        assertEq(r.length, 0);
    }
}
