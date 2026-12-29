// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatProxy} from "./FiatLike.sol";

/// Deployment by the public CREATE2 deployer, and two of the contract side by side.
contract MonthlyDeploymentTest is Test {
    address constant DEPLOYER = 0x4e59b44847b379578588920cA78FbF26c0B4956C;
    bytes constant DEPLOYER_CODE = hex"7fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffe03601600081602082378035828234f58015156039578182fd5b8082525050506014600cf3";
    address constant USDC = 0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48;
    bytes32 constant SALT = bytes32(uint256(0x4e45444156414800));
    bytes32 constant RUNTIME = 0x312357ae4fd3f7c27bb1c6bb4009a43ca29002c079ca0b0804ac62f867c1316f;

    function setUp() public { vm.warp(1798434000); vm.etch(DEPLOYER, DEPLOYER_CODE); }
    function initcode(address coin) internal pure returns (bytes memory) { return abi.encodePacked(type(Monthly).creationCode, abi.encode(coin)); }
    function place(bytes32 salt, bytes memory code) internal pure returns (address) { return vm.computeCreate2Address(salt, keccak256(code), DEPLOYER); }
    function send(address who, bytes32 salt, bytes memory code) internal returns (bool ok, address at) {
        bytes memory out;
        vm.prank(who, who);
        (ok, out) = DEPLOYER.call(abi.encodePacked(salt, code));
        if (ok) { assertEq(out.length, 20); at = address(bytes20(out)); }
    }

    /// Whoever sends it, the same bytes stand at the same address with the same coin; sending it again fails
    /// and changes nothing.
    function testFuzz_whoever_deploys_it_deploys_the_same(address first) public {
        vm.assume(first != DEPLOYER);
        bytes memory code = initcode(USDC);
        (bool ok, address at) = send(first, SALT, code);
        assertTrue(ok);
        assertEq(at, place(SALT, code));
        assertEq(at.codehash, RUNTIME);
        assertEq(address(Monthly(at).token()), USDC);
        (bool again,) = send(address(this), SALT, code);
        assertFalse(again);
        assertEq(at.codehash, RUNTIME);
    }
    /// Another coin, other code or another salt is another address, and leaves the first one free.
    function testFuzz_anything_else_is_elsewhere(address coin, bytes32 salt, bytes calldata tail) public {
        vm.assume(coin != USDC && salt != SALT && tail.length > 0);
        address at = place(SALT, initcode(USDC));
        (bool a, address x) = send(address(1), SALT, initcode(coin));
        (bool b, address y) = send(address(1), salt, initcode(USDC));
        (bool d, address z) = send(address(1), SALT, abi.encodePacked(initcode(USDC), tail));
        assertTrue(a && b && d);
        assertTrue(x != at && y != at && z != at);
        assertEq(address(Monthly(x).token()), coin);
        assertTrue(x.codehash != RUNTIME);
        assertEq(y.codehash, RUNTIME);
        assertEq(z.codehash, RUNTIME); // bytes behind the argument are not read: the same contract elsewhere
        assertEq(at.code.length, 0);
        (bool ok, address here) = send(address(this), SALT, initcode(USDC));
        assertTrue(ok);
        assertEq(here, at);
    }
    /// An argument that is no clean address, one cut short and money sent along deploy nothing.
    function testFuzz_an_unclean_argument_deploys_nothing(uint96 high, uint8 cut) public {
        vm.assume(high != 0);
        (bool ok,) = send(address(1), SALT, abi.encodePacked(type(Monthly).creationCode, uint256(high) << 160 | uint160(USDC)));
        assertFalse(ok);
        bytes memory code = initcode(USDC);
        uint256 n = code.length - bound(cut, 1, 32);
        assembly { mstore(code, n) }
        (ok,) = send(address(1), SALT, code);
        assertFalse(ok);
        (ok,) = DEPLOYER.call{value: 1}(abi.encodePacked(SALT, initcode(USDC)));
        assertFalse(ok);
        assertEq(DEPLOYER.balance, 0);
    }
    /// Too little gas leaves nothing at the address, and it can be sent again.
    function test_too_little_gas_deploys_whole_or_nothing() public {
        bytes memory code = initcode(USDC);
        address at = place(SALT, code);
        bytes memory d = abi.encodePacked(SALT, code);
        uint256 s = vm.snapshotState();
        uint256 least;
        for (uint256 g = 30_000; g < 2_000_000; g += 9_973) {
            (bool ok,) = DEPLOYER.call{gas: g}(d);
            assertEq(at.code.length, ok ? 6506 : 0);
            if (ok) assertEq(at.codehash, RUNTIME);
            if (ok && least == 0) least = g;
            if (!ok) assertEq(least, 0);
            vm.revertToState(s);
        }
        emit log_named_uint("least gas that deploys", least);
        (bool sent,) = DEPLOYER.call(d);
        assertTrue(sent);
        assertEq(at.codehash, RUNTIME);
    }
    /// Its code has no way to run other code in its own place and no way to be removed.
    function test_the_code_stays_what_it_is() public {
        bytes memory code = address(new Monthly(IERC20(USDC))).code;
        assertEq(keccak256(code), RUNTIME);
        for (uint256 i; i < code.length; i++) {
            uint8 o = uint8(code[i]);
            assertTrue(o != 0xf0 && o != 0xf2 && o != 0xf4 && o != 0xf5 && o != 0xff, vm.toString(i));
            if (o >= 0x60 && o <= 0x7f) i += o - 0x5f;
        }
    }

    /// Two contracts of one coin know nothing of each other: the same number is the same name in both, and
    /// each has its own plan under it, its own allowance and its own rounds.
    function test_two_side_by_side() public {
        FiatLogic c = FiatLogic(address(new FiatProxy()));
        (, address x) = send(address(1), 0, initcode(address(c)));
        (, address y) = send(address(1), bytes32(uint256(1)), initcode(address(c)));
        (Monthly a, Monthly b) = (Monthly(x), Monthly(y));
        (address reader, uint256 key) = makeAddrAndKey("reader");
        address to = address(0xB0B);
        c.mint(reader, 100e6);
        // a permission names the contract it is for
        (uint8 v, bytes32 r, bytes32 s) = vm.sign(key, c.digest(reader, x, 60e6, 0, type(uint256).max));
        vm.startPrank(reader);
        vm.expectRevert("ERC20: transfer amount exceeds allowance");
        b.openWithPermit(0, to, 5e6, 12, 60e6, type(uint256).max, v, r, s);
        bytes32 id = a.openWithPermit(0, to, 5e6, 12, 60e6, type(uint256).max, v, r, s);
        c.approve(y, 7e6);
        assertEq(b.open(0, to, 1e6, 3), id);
        vm.stopPrank();
        bytes32[] memory l = new bytes32[](1);
        l[0] = id;
        vm.prank(to);
        a.cancelAll(to);
        assertEq(b.rounds(to), 0);
        vm.warp(block.timestamp + 28 days);
        vm.startPrank(to);
        assertEq(a.charge(l), 0);
        assertEq(b.charge(l), 1e6);
        vm.stopPrank();
        assertEq(c.allowance(reader, x), 55e6);
        assertEq(c.allowance(reader, y), 5e6);
        vm.prank(reader);
        b.cancel(l);
        (,,,, uint24 end,,) = a.plans(id);
        assertGt(end, 0);
    }
    /// Taken to the wrong contract, a leaving fails aloud where the name is unknown there.
    function test_a_leaving_at_the_wrong_contract_is_refused() public {
        FiatLogic c = FiatLogic(address(new FiatProxy()));
        (Monthly a, Monthly b) = (new Monthly(IERC20(address(c))), new Monthly(IERC20(address(c))));
        address reader = address(0x4EAD);
        c.mint(reader, 100e6);
        vm.startPrank(reader);
        c.approve(address(a), 60e6);
        bytes32[] memory l = new bytes32[](1);
        l[0] = a.open(0, address(0xB0B), 5e6, 12);
        vm.expectRevert(Monthly.NotAllowed.selector);
        b.cancel(l);
        a.cancel(l);
        vm.stopPrank();
    }
    /// A permission of one chain is none on another where the coin counts the chain in, as USDC does.
    function test_a_permission_of_another_chain() public {
        FiatLogic c = FiatLogic(address(new FiatProxy()));
        Monthly a = new Monthly(IERC20(address(c)));
        (address reader, uint256 key) = makeAddrAndKey("reader");
        c.mint(reader, 100e6);
        vm.chainId(1);
        (uint8 v, bytes32 r, bytes32 s) = vm.sign(key, c.digest(reader, address(a), 60e6, 0, type(uint256).max));
        vm.chainId(10001);
        vm.prank(reader);
        vm.expectRevert("ERC20: transfer amount exceeds allowance");
        a.openWithPermit(0, address(0xB0B), 5e6, 12, 60e6, type(uint256).max, v, r, s);
    }
}
