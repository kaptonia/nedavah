// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatProxy} from "./FiatLike.sol";

/// A payee, or its company, made to do harm. `mode` can be changed at any time.
contract Hostile {
    Monthly public m; uint256 public mode; address public named; bytes32[] ids; bytes32 id0;
    constructor(Monthly m_) { m = m_; named = address(this); }
    function set(uint256 k) external { mode = k; }
    function name(address a) external { named = a; }
    function aim(bytes32 id) external { ids = [id]; id0 = id; }
    function go(bytes calldata d) external returns (bytes memory) { (bool ok, bytes memory r) = address(m).call(d); require(ok); return r; }
    fallback() external {
        uint256 k = mode; address a = named;
        if (k == 1) { assembly { invalid() } }
        if (k == 2) { assembly { return(0, 1000000) } }
        if (k == 3) { assembly { revert(0, 1000000) } }
        if (k == 4) { while (true) {} }
        if (k == 5) { // tries to end and to take from inside the question
            (bool x,) = address(m).call(abi.encodeCall(m.cancelAll, (address(this)))); (bool y,) = address(m).call(abi.encodeCall(m.cancel, (ids))); (bool z,) = address(m).call(abi.encodeCall(m.charge, (ids))); require(!x && !y && !z); revert("nothing done");
        }
        if (msg.sig == bytes4(keccak256("company()"))) { if (k == 6 && gasleft() % 2 == 0) a = address(0); assembly { mstore(0, a) return(0, 32) } }
        if (k == 7) { assembly { mstore(0, 1) return(0, 160) } } // everybody belongs
        assembly { mstore(0, 0) return(0, 160) }
    }
}
/// A wallet that answers nothing, as one a person hands their account to.
contract Wallet { function run(address t, bytes calldata d) external returns (bytes memory) { (bool ok, bytes memory r) = t.call(d); require(ok); return r; } }
contract Plain { function hello() external pure returns (uint256) { return 1; } }

contract MonthlyPayeeTest is Test {
    FiatLogic c; Monthly m; Hostile h; address reader = address(0x4EAD); address other = address(0x0DD); address to = address(0xB0B); address stranger = address(0xBAD);
    uint256 constant T0 = 1798434000; uint256 constant JAN = T0 + 28 days;
    function setUp() public { vm.warp(T0); c = FiatLogic(address(new FiatProxy())); m = new Monthly(IERC20(address(c))); h = new Hostile(m); ready(reader); ready(other); }
    function ready(address a) internal { c.mint(a, 1000e6); vm.prank(a); c.approve(address(m), 1000e6); }
    function start(address who, address t, uint256 salt) internal returns (bytes32) { vm.prank(who); return m.open(bytes32(salt), t, 5e6, 12); }
    function one(bytes32 id) internal pure returns (bytes32[] memory l) { l = new bytes32[](1); l[0] = id; }
    function end(bytes32 id) internal view returns (uint24 e) { (,,,, e,,) = m.plans(id); }
    function refusedAll(address who, bytes32 id, address t) internal {
        vm.startPrank(who); bytes[3] memory d = [abi.encodeCall(m.charge, (one(id))), abi.encodeCall(m.cancel, (one(id))), abi.encodeCall(m.cancelAll, (t))];
        for (uint256 i; i < 3; i++) { (bool ok,) = address(m).call{gas: 5e6}(d[i]); assertFalse(ok); } vm.stopPrank(); assertGt(end(id), 0); assertEq(m.rounds(t), 0);
    }

    /// Whatever the payee's code does when asked, the reader ends the plan, and at the same price.
    function test_no_payee_keeps_a_reader() public {
        for (uint256 k; k < 8; k++) { h.set(0); bytes32 id = start(reader, address(h), k); h.set(k); vm.prank(reader); uint256 g = gasleft(); m.cancel{gas: 100_000}(one(id)); assertLt(g - gasleft(), 60_000); assertEq(end(id), 0); }
    }
    /// It also keeps nobody out of the plans of others.
    function test_a_hostile_payee_stands_in_nobodys_way() public {
        bytes32 bad = start(reader, address(h), 1); bytes32 good = start(reader, to, 2); vm.warp(JAN);
        for (uint256 k = 1; k < 7; k++) { h.set(k); bytes32[] memory l = new bytes32[](2); l[0] = good; l[1] = bad; vm.prank(to); (bool ok,) = address(m).call{gas: 5e6}(abi.encodeCall(m.charge, (l))); assertFalse(ok); (,,, uint24 last,,,) = m.plans(good); assertEq(last, 2026 * 12 + 11); refusedAll(stranger, bad, address(h)); }
        vm.prank(to); assertEq(m.charge(one(good)), 5e6);
    }
    /// It may let anybody come in its name. They get nothing by it, and end nothing.
    function test_a_payee_that_admits_everybody_is_still_the_one_paid() public {
        bytes32 id = start(reader, address(h), 1); bytes32 good = start(other, to, 1); h.set(7); vm.warp(JAN); vm.prank(stranger); assertEq(m.charge(one(id)), 5e6); assertEq(c.balanceOf(address(h)), 10e6); assertEq(c.balanceOf(stranger), 0);
        vm.prank(stranger); assertEq(m.charge(one(id)), 0);
        vm.startPrank(stranger); vm.expectRevert(Monthly.NotAllowed.selector); m.cancel(one(id)); vm.expectRevert(Monthly.NotAllowed.selector); m.cancelAll(address(h)); vm.expectRevert(Monthly.NotAllowed.selector); m.charge(one(good)); vm.stopPrank();
    }
    /// The address it names as its company is no company: a wallet, nothing, a built-in contract,
    /// itself, the coin, Monthly. Nobody comes by it; only the address named can end, as the payee let it.
    function test_a_company_that_is_none(address who) public {
        vm.assume(who != address(h) && who != reader && uint160(who) > 0x1000); vm.setEvmVersion("prague"); bytes32 id = start(reader, address(h), 1); vm.warp(JAN);
        for (uint256 k; k < 24; k++) { address a = k < 18 ? address(uint160(k)) : k == 18 ? address(0x100) : [address(h), address(c), address(m), address(0xE0A), address(new Plain())][k - 19]; vm.assume(who != a); h.name(a); refusedAll(who, id, address(h)); }
        h.name(stranger); vm.prank(stranger); vm.expectRevert(Monthly.NotAllowed.selector); m.charge(one(id)); vm.prank(stranger); m.cancel(one(id)); assertEq(end(id), 0);
    }
    /// A payee whose code is another later on changes who may come, and neither the sum nor the place.
    function test_a_payee_with_other_code_at_its_address() public {
        bytes32 id = start(reader, address(h), 1); vm.warp(JAN); Hostile x = new Hostile(m); vm.etch(address(h), address(new Plain()).code); vm.prank(stranger); vm.expectRevert(Monthly.NotAllowed.selector); m.charge(one(id));
        vm.etch(address(h), address(x).code); h.name(address(h)); h.set(7); vm.prank(stranger); assertEq(m.charge(one(id)), 5e6); vm.prank(stranger); assertEq(m.charge(one(id)), 0); assertEq(c.balanceOf(address(h)), 10e6);
        vm.etch(address(h), ""); vm.warp(JAN + 30 days); vm.prank(stranger); vm.expectRevert(Monthly.NotAllowed.selector); m.charge(one(id)); vm.prank(address(h)); assertEq(m.charge(one(id)), 5e6);
    }
    /// A person whose wallet runs code (EIP-7702) is paid and comes as before.
    function test_a_wallet_that_runs_code() public {
        vm.setEvmVersion("prague"); (address who, uint256 pk) = makeAddrAndKey("person"); bytes32 id = start(reader, who, 1); vm.signAndAttachDelegation(address(new Wallet()), pk); (bool sent,) = who.call(abi.encodeCall(Wallet.run, (address(m), abi.encodeCall(m.MOST_MONTHS, ())))); assertTrue(sent); assertEq(who.code.length, 23); vm.warp(JAN);
        refusedAll(stranger, id, who); vm.prank(who); assertEq(m.charge(one(id)), 5e6); vm.warp(JAN + 30 days); Wallet(who).run(address(m), abi.encodeCall(m.charge, (one(id)))); assertEq(c.balanceOf(who), 15e6);
        vm.prank(who); m.cancelAll(who); vm.warp(JAN + 60 days); vm.prank(who); assertEq(m.charge(one(id)), 0);
    }
    /// The contract is never its own payee: it has no way to pass a coin on.
    function test_the_contract_is_never_paid() public {
        vm.prank(reader); try m.open(0, address(m), 5e6, 12) { } catch { }
        assertEq(c.balanceOf(address(m)), 0, "a coin that nobody can take out"); assertEq(c.balanceOf(reader), 1000e6);
    }
}
