// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;
import "./ChelekBase.sol";
import {ChelekBook} from "../src/ChelekBook.sol";
import {ChelekCopies} from "../src/ChelekCopies.sol";
import {MONTHLY_BUILD, MONTHLY_TABLE, CHELEK_TABLE} from "./Where.sol";

/// Monthly as far as these tests call it. Its source is never compiled in this tree: the bytes
/// that run are read from its own build, under its own settings.
interface IMonthly {
    error NotAllowed();
    function open(bytes32 salt, address to, uint96 amount, uint8 months) external returns (bytes32 id);
    function charge(bytes32[] calldata ids) external returns (uint256 taken);
    function cancel(bytes32[] calldata ids) external;
    function cancelAll(address to) external;
    function rounds(address to) external view returns (uint8);
    function token() external view returns (address);
}
contract RealCoin { mapping(address => uint256) public balanceOf; mapping(address => mapping(address => uint256)) public allowance; function mint(address a, uint256 v) external { balanceOf[a] += v; } function approve(address s, uint256 v) external returns (bool) { allowance[msg.sender][s] = v; return true; } function transfer(address t, uint256 v) external returns (bool) { balanceOf[msg.sender] -= v; balanceOf[t] += v; return true; } function transferFrom(address f, address t, uint256 v) external returns (bool) { allowance[f][msg.sender] -= v; balanceOf[f] -= v; balanceOf[t] += v; return true; } }
contract RealTest is ChelekBase {
    Chelek co; IMonthly m; RealCoin c; address led; address reader = address(0x4EAD); address boss = address(0xB055); bytes32[] ids;
    function setUp() public { setUpBase(); vm.chainId(1); co = foundDefault(); led = co.ledger(); c = new RealCoin(); m = monthly(address(c)); c.mint(reader, 1e12); vm.startPrank(reader); c.approve(address(m), type(uint256).max); for (uint256 i; i < 3; i++) ids.push(m.open(bytes32(i), led, 5e6, 12)); vm.stopPrank(); }
    /// Monthly from the creation code of its build, with the coin as the constructor's argument.
    function monthly(address coin) internal returns (IMonthly x) { bytes memory code = abi.encodePacked(vm.getCode(MONTHLY_BUILD), abi.encode(coin)); assembly { x := create(0, add(code, 32), mload(code)) } require(address(x).code.length != 0, "no code"); }
    /// What a table says under `key`: the text between the backticks of its row.
    function row(string memory table, string memory key) internal view returns (string memory) {
        string memory file = vm.readFile(table); string memory mark = string.concat("| `", key, "` | `"); uint256 from = vm.indexOf(file, mark); require(from != type(uint256).max, "no such row"); from += bytes(mark).length;
        bytes memory f = bytes(file); uint256 to = from; while (f[to] != "`") to++; bytes memory v = new bytes(to - from); for (uint256 i; i < v.length; i++) v[i] = f[from + i]; return string(v);
    }
    function passed(address who, bytes memory d, address to, bool affirm) internal { uint256 id = post(co, who, oneCall(to, d)); if (affirm) { vm.prank(A); co.affirm(id); vm.prank(B); co.affirm(id); } warpPast(co, id); co.executeProposal(id); }

    // ---- which bytes run

    /// The company's side is the standard of its table: the six contracts land at the table's
    /// addresses, and the company, its wallet, its ledger and the calculator carry its code hashes.
    function test_the_company_side_runs_the_bytes_of_the_standards_table() public {
        assertEq(address(logic), vm.parseAddress(row(CHELEK_TABLE, "logic"))); assertEq(address(walletLogic), vm.parseAddress(row(CHELEK_TABLE, "walletLogic"))); assertEq(address(ledgerLogic), vm.parseAddress(row(CHELEK_TABLE, "ledgerLogic")));
        assertEq(deployThrough(keccak256("chelek/1/book"), type(ChelekBook).creationCode), vm.parseAddress(row(CHELEK_TABLE, "bookLogic")));
        address copies = deployThrough(keccak256("chelek/1/copies"), type(ChelekCopies).creationCode); assertEq(copies, vm.parseAddress(row(CHELEK_TABLE, "copies"))); assertEq(copies.codehash, vm.parseBytes32(row(CHELEK_TABLE, "copiesCodeHash")));
        address clock = vm.parseAddress(row(CHELEK_TABLE, "clock")); assertEq(clock.codehash, vm.parseBytes32(row(CHELEK_TABLE, "clockCodeHash")));
        assertEq(address(co).codehash, vm.parseBytes32(row(CHELEK_TABLE, "proxyCodeHash"))); assertEq(co.wallet().codehash, vm.parseBytes32(row(CHELEK_TABLE, "walletCodeHash"))); assertEq(led.codehash, vm.parseBytes32(row(CHELEK_TABLE, "ledgerCodeHash")));
    }
    /// Monthly's side is the build of its own table, and the plans here are paid in the coin it was given.
    function test_monthly_runs_the_bytes_of_its_own_table() public view {
        bytes memory code = vm.getCode(MONTHLY_BUILD); assertEq(keccak256(code), vm.parseBytes32(row(MONTHLY_TABLE, "creationCodeHash"))); assertEq(code.length, vm.parseUint(row(MONTHLY_TABLE, "creationCodeSize"))); assertEq(address(m).code.length, vm.parseUint(row(MONTHLY_TABLE, "runtimeCodeSize"))); assertEq(m.token(), address(c));
    }

    // ---- a company of the standard as the payee

    function test_holders_take_and_the_seats_are_paid() public {
        vm.warp(vm.getBlockTimestamp() + 40 days); vm.prank(C); uint256 got = m.charge(ids); assertEq(got, 15e6); assertEq(c.balanceOf(led), 30e6); uint256 all = co.seatCount();
        address[3] memory h = [A, B, C]; for (uint256 i; i < 3; i++) { vm.prank(h[i]); co.withdraw(address(c)); assertEq(c.balanceOf([FA, FB, FC][i]), 30e6 * co.seatsOf(h[i]) / all); }
    }
    function test_a_manager_takes_until_dismissed() public {
        vm.warp(vm.getBlockTimestamp() + 40 days); vm.prank(boss); vm.expectRevert(IMonthly.NotAllowed.selector); m.charge(ids); string[] memory tags = new string[](1); tags[0] = "nedavah"; passed(A, abi.encodeCall(co.appoint, (boss, tags)), address(co), true); vm.warp(vm.getBlockTimestamp() + 40 days); vm.prank(boss); assertEq(m.charge(ids), 15e6);
        vm.prank(C); co.dismiss(boss); vm.warp(vm.getBlockTimestamp() + 40 days); vm.prank(boss); vm.expectRevert(IMonthly.NotAllowed.selector); m.charge(ids);
    }
    function test_who_sold_their_seats_does_not() public { uint256 n = co.seatsOf(C); vm.prank(C); co.transferSeats(address(0xD), n); vm.warp(vm.getBlockTimestamp() + 40 days); vm.prank(C); vm.expectRevert(IMonthly.NotAllowed.selector); m.charge(ids); vm.prank(address(0xD)); assertEq(m.charge(ids), 15e6); }
    function test_only_a_proposal_ends_them_and_one_holder_stops_it() public {
        vm.prank(A); vm.expectRevert(IMonthly.NotAllowed.selector); m.cancelAll(led); vm.prank(co.wallet()); vm.expectRevert(IMonthly.NotAllowed.selector); m.cancelAll(led);
        uint256 id = post(co, A, oneCall(address(m), abi.encodeCall(m.cancelAll, (led)))); vm.prank(C); co.object(id); vm.expectRevert(); co.executeProposal(id); assertEq(m.rounds(led), 0);
        id = post(co, B, oneCall(address(m), abi.encodeCall(m.cancelAll, (led)))); vm.prank(reader); bytes32 late = m.open(bytes32(uint256(77)), led, 1e6, 12); warpPast(co, id); co.executeProposal(id); assertEq(m.rounds(led), 1);
        ids.push(late); vm.warp(vm.getBlockTimestamp() + 40 days); vm.prank(A); assertEq(m.charge(ids), 0); vm.prank(reader); bytes32 fresh = m.open(bytes32(uint256(78)), led, 1e6, 12); bytes32[] memory l = new bytes32[](1); l[0] = fresh; vm.warp(vm.getBlockTimestamp() + 40 days); vm.prank(A); assertEq(m.charge(l), 1e6);
    }
    function test_a_proposal_ends_one() public { bytes32[] memory l = new bytes32[](1); l[0] = ids[1]; passed(B, abi.encodeCall(m.cancel, (l)), address(m), false); vm.warp(vm.getBlockTimestamp() + 40 days); vm.prank(A); assertEq(m.charge(ids), 10e6); }
}
