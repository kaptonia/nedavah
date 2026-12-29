// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatProxy} from "./FiatLike.sol";

/// Code a person hands their wallet to (EIP-7702), answering a call it does not know in one of the
/// ways wallets do. The way is part of the code, since a delegate finds the wallet's storage and not its own.
contract Delegate {
    uint256 immutable how;
    address immutable firm;
    bool immutable signs;
    constructor(uint256 h, address f, bool s) { how = h; firm = f; signs = s; }
    function run(address t, bytes calldata d) external payable returns (bytes memory r) {
        require(msg.sender == address(this));
        bool ok;
        (ok, r) = t.call(d);
        if (!ok) assembly { revert(add(r, 32), mload(r)) }
    }
    function isValidSignature(bytes32 h, bytes calldata s) external view returns (bytes4) {
        require(signs);
        return ecrecover(h, uint8(s[64]), bytes32(s[:32]), bytes32(s[32:64])) == address(this) ? this.isValidSignature.selector : bytes4(0);
    }
    receive() external payable {}
    fallback() external payable {
        uint256 k = how;
        uint256 w;
        if (k == 0) return;
        if (k == 1) revert("unknown");
        if (k == 2) w = 0;
        if (k == 3) w = 1;
        if (k == 4) w = uint160(msg.sender);
        if (k == 5) w = uint160(address(this));
        if (k == 6) w = uint256(bytes32(msg.sig));
        if (k == 7) { assembly { calldatacopy(0, 0, calldatasize()) return(0, calldatasize()) } }
        if (k == 8) { assembly { invalid() } }
        if (k == 9) w = uint160(firm);
        if (k == 10) w = uint160(tx.origin);
        assembly { mstore(0, w) return(0, 32) }
    }
}
contract Firm {
    mapping(address => bool) public holds;
    function seat(address a) external { holds[a] = true; }
    function managerOf(address) external pure returns (bool, uint32, string[] memory t) { return (false, 0, t); }
    function act(address t, bytes calldata d) external { (bool ok,) = t.call(d); require(ok); }
}
/// A coin that asks a wallet with code whether a permission is its own, as USDC does (ERC-1271).
contract AskingCoin {
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;
    mapping(address => uint256) public nonces;
    function mint(address a, uint256 v) external { balanceOf[a] += v; }
    function approve(address s, uint256 v) external returns (bool) { allowance[msg.sender][s] = v; return true; }
    function digest(address o, address s, uint256 v, uint256 n, uint256 d) public view returns (bytes32) { return keccak256(abi.encode(o, s, v, n, d, address(this), block.chainid)); }
    function permit(address o, address s, uint256 v, uint256 d, uint8 vv, bytes32 r, bytes32 ss) external {
        require(block.timestamp <= d);
        bytes32 h = digest(o, s, v, nonces[o]++, d);
        if (o.code.length == 0) require(ecrecover(h, vv, r, ss) == o);
        else {
            (bool ok, bytes memory a) = o.staticcall(abi.encodeWithSignature("isValidSignature(bytes32,bytes)", h, abi.encodePacked(r, ss, vv)));
            require(ok && a.length >= 32 && abi.decode(a, (bytes32)) == bytes32(bytes4(0x1626ba7e)));
        }
        allowance[o][s] = v;
    }
    function transferFrom(address f, address t, uint256 v) external returns (bool) { allowance[f][msg.sender] -= v; balanceOf[f] -= v; balanceOf[t] += v; return true; }
}

/// A person's wallet that runs code: what its answers let others do, before the code is there,
/// while it is, and after it is gone.
contract MonthlyDelegatedTest is Test {
    FiatLogic c;
    Monthly m;
    Firm firm;
    address reader = address(0x4EAD);
    address stranger = address(0xBAD);
    address holder = address(0x5EA1);
    address to;
    uint256 key;
    uint256 constant T0 = 1798434000;

    function setUp() public {
        vm.warp(T0);
        vm.setEvmVersion("prague");
        c = FiatLogic(address(new FiatProxy()));
        m = new Monthly(IERC20(address(c)));
        firm = new Firm();
        firm.seat(holder);
        c.mint(reader, 1000e6);
        vm.prank(reader);
        c.approve(address(m), 1000e6);
        (to, key) = makeAddrAndKey("person");
    }
    function one(bytes32 id) internal pure returns (bytes32[] memory l) { l = new bytes32[](1); l[0] = id; }
    function tries(address who, bytes memory d) internal returns (bool ok) {
        uint256 s = vm.snapshotState();
        vm.prank(who, who);
        (ok,) = address(m).call{gas: 3e6}(d);
        vm.revertToState(s);
    }
    function wear(address code) internal {
        vm.signAndAttachDelegation(code, key);
        (bool ok,) = address(0xE0A).call("");
        assertTrue(ok);
        assertEq(to.code.length, code == address(0) ? 0 : 23);
    }
    function closed(address who, bytes32 id) internal {
        assertFalse(tries(who, abi.encodeCall(m.charge, (one(id)))));
        assertFalse(tries(who, abi.encodeCall(m.cancel, (one(id)))));
        assertFalse(tries(who, abi.encodeCall(m.cancelAll, (to))));
    }
    function own(bytes32 id) internal {
        assertTrue(tries(to, abi.encodeCall(m.charge, (one(id)))));
        assertTrue(tries(to, abi.encodeCall(m.cancel, (one(id)))));
        assertTrue(tries(to, abi.encodeCall(m.cancelAll, (to))));
        vm.prank(reader);
        uint256 s = vm.snapshotState();
        m.cancel{gas: 60_000}(one(id));
        vm.revertToState(s);
    }

    /// No answer a wallet gives to a call it does not know lets anybody in; the person and the reader
    /// lose nothing by it, and all is as before once the code is gone.
    function test_a_wallets_usual_answers_admit_nobody() public {
        vm.prank(reader);
        bytes32 id = m.open(0, to, 5e6, 12);
        for (uint256 k; k < 9; k++) {
            vm.warp(T0 + 28 days);
            closed(stranger, id);
            wear(address(new Delegate(k, address(0), true)));
            closed(stranger, id);
            closed(holder, id);
            own(id);
            wear(address(0));
            closed(stranger, id);
            own(id);
        }
    }
    /// The person comes by a call their wallet's code makes, and the money is in that same wallet.
    function test_the_wallet_comes_by_its_own_code() public {
        vm.prank(reader);
        bytes32 id = m.open(0, to, 5e6, 12);
        wear(address(new Delegate(1, address(0), true)));
        vm.warp(T0 + 28 days);
        vm.prank(to);
        Delegate(payable(to)).run(address(m), abi.encodeCall(m.charge, (one(id))));
        assertEq(c.balanceOf(to), 10e6);
    }
    /// A wallet whose code names a company is that company's ledger as long as the code is there: its
    /// people come, only it ends, and what they take is in the wallet.
    function test_a_wallet_that_names_a_company() public {
        vm.prank(reader);
        bytes32 id = m.open(0, to, 5e6, 12);
        vm.warp(T0 + 28 days);
        wear(address(new Delegate(9, address(firm), true)));
        closed(stranger, id);
        assertFalse(tries(holder, abi.encodeCall(m.cancel, (one(id)))));
        assertFalse(tries(holder, abi.encodeCall(m.cancelAll, (to))));
        assertTrue(tries(address(firm), abi.encodeCall(m.cancelAll, (to))));
        vm.prank(holder);
        assertEq(m.charge(one(id)), 5e6);
        assertEq(c.balanceOf(to), 10e6);
        assertEq(c.balanceOf(holder), 0);
        own(id);
        wear(address(0));
        closed(holder, id);
        closed(address(firm), id);
    }
    /// A wallet that names whoever sent the transaction has said that anybody is its company. They
    /// can end what was opened for it, and take nothing.
    function test_a_wallet_that_names_whoever_asks() public {
        vm.prank(reader);
        bytes32 id = m.open(0, to, 5e6, 12);
        vm.warp(T0 + 28 days);
        wear(address(new Delegate(10, address(0), true)));
        assertFalse(tries(stranger, abi.encodeCall(m.charge, (one(id)))));
        assertTrue(tries(stranger, abi.encodeCall(m.cancelAll, (to))));
        wear(address(0));
        closed(stranger, id);
    }
    /// A reader whose wallet runs code pays, is charged and leaves as anybody, whatever that code answers.
    function test_a_reader_whose_wallet_runs_code() public {
        address payee = address(0xB0B);
        c.mint(to, 100e6);
        for (uint256 k; k < 11; k++) {
            vm.warp(T0);
            wear(address(new Delegate(k, address(firm), true)));
            vm.startPrank(to);
            Delegate(payable(to)).run(address(c), abi.encodeCall(c.approve, (address(m), 60e6)));
            bytes32 id = abi.decode(Delegate(payable(to)).run(address(m), abi.encodeCall(m.open, (bytes32(k), payee, 1e6, 12))), (bytes32));
            vm.stopPrank();
            assertEq(id, m.idOf(to, bytes32(k)));
            vm.warp(T0 + 28 days);
            assertFalse(tries(stranger, abi.encodeCall(m.cancel, (one(id)))));
            assertFalse(tries(address(firm), abi.encodeCall(m.cancel, (one(id)))));
            vm.prank(payee);
            assertEq(m.charge(one(id)), 1e6);
            vm.prank(to);
            m.cancel{gas: 60_000}(one(id));
            vm.warp(T0 + 60 days);
            vm.prank(payee);
            assertEq(m.charge(one(id)), 0);
        }
        assertEq(c.balanceOf(to), 100e6 - 22e6);
    }
    /// The coin asks a wallet with code whether the permission is its own. Where the code cannot say so
    /// the permission is not given, and an opening that depends on it leaves nothing behind.
    function test_a_signed_permission_of_a_wallet_with_code() public {
        AskingCoin a = new AskingCoin();
        Monthly n = new Monthly(IERC20(address(a)));
        a.mint(to, 100e6);
        for (uint256 k; k < 2; k++) {
            wear(address(new Delegate(1, address(0), k == 1)));
            (uint8 v, bytes32 r, bytes32 s) = vm.sign(key, a.digest(to, address(n), 15e6, a.nonces(to), T0 + 1 days));
            vm.prank(to, to);
            if (k == 0) vm.expectRevert();
            n.openWithPermit(0, address(0xB0B), 5e6, 3, 15e6, T0 + 1 days, v, r, s);
            (address payer,,,,,,) = n.plans(n.idOf(to, 0));
            assertEq(payer, k == 1 ? to : address(0));
            assertEq(a.allowance(to, address(n)), k == 1 ? 10e6 : 0);
        }
    }
}
