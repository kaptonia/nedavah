// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test, Vm} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatCoin} from "./support/FiatCoin.sol";

/// A company whose people come and go, and which can stop answering as a company does.
contract House {
    mapping(address => bool) public seated;
    mapping(address => bool) public manages;
    uint8 public manner;
    function seat(address a, bool on) external { seated[a] = on; }
    function manage(address a, bool on) external { manages[a] = on; }
    function behave(uint8 k) external { manner = k; }
    function holds(address a) external view returns (bool) {
        uint256 w = seated[a] ? 1 : 0;
        if (manner == 1) revert("no answer");
        if (manner == 2) w = w * 2;
        if (manner == 3) assembly { revert(0, 900000) }
        if (manner == 4) assembly { mstore(0, w) return(0, 31) }
        if (manner == 5) assembly { mstore(0, w) return(0, 200000) }
        assembly { mstore(0, w) return(0, 32) }
    }
    function managerOf(address a) external view returns (bool, uint32, string[] memory tags) {
        if (manner == 1) revert("no answer");
        if (manner == 4) assembly { mstore(0, 1) return(0, 96) }
        return (manages[a], 1, tags);
    }
}

/// A payee that names a company, another one a moment later, or answers what is no address.
contract Till {
    address public named;
    uint8 public manner;
    function name(address c) external { named = c; }
    function behave(uint8 k) external { manner = k; }
    function company() external view {
        uint256 w = uint160(named);
        uint8 k = manner;
        if (k == 1) revert("no answer");
        if (k == 2) assembly { revert(0, 900000) }
        if (k == 3) assembly { mstore(0, w) return(0, 31) }
        if (k == 4) assembly { mstore(0, w) return(0, 64) }
        if (k == 5) assembly { mstore(0, or(w, shl(160, 1))) return(0, 32) }
        if (k == 6) assembly { return(0, 300000) }
        assembly { mstore(0, w) return(0, 32) }
    }
}

/// The same eleven addresses are readers, payees, companies and strangers at once. The books keep
/// for each plan the set of months it has paid, counted from the month it was opened in, and end
/// the plans of a payee one by one; they know no last month, no end month and no round. Before
/// each call the books say whether it goes through, with what refusal, and every log it leaves in
/// its order; after it every wallet and every permission is counted.
contract Town is Test {
    struct Entry { address payer; address to; uint256 amount; uint256 months; uint256 born; uint256 paid; uint256 at; bool over; }

    FiatLogic public coin;
    Monthly public m;
    House[2] public houses;
    Till[2] public tills;
    uint256[6] keys = [uint256(0xB1), 0xB2, 0xB3, 0xB4, 0xB5, 0xB6];
    address[] public all;
    bytes32[] public ids;
    mapping(bytes32 => Entry) entries;
    mapping(address => uint256) bal;
    mapping(address => uint256) allow;
    mapping(address => bool) listed;
    bool paused;
    mapping(address => uint256) public endings;
    mapping(string => uint256) public did;

    // the calendar, walked month by month from January 1970
    uint256 year = 1970;
    uint256 month = 1;
    uint256 starts;
    uint256 count;

    constructor(uint256 begin) {
        vm.warp(begin);
        walk();
        coin = FiatLogic(address(new FiatCoin(address(new FiatLogic()))));
        m = new Monthly(IERC20(address(coin)));
        for (uint256 i; i < 6; i++) all.push(vm.addr(keys[i]));
        for (uint256 i; i < 2; i++) { houses[i] = new House(); tills[i] = new Till(); tills[i].name(address(houses[i])); }
        all.push(address(houses[0])); all.push(address(houses[1])); all.push(address(tills[0])); all.push(address(tills[1])); all.push(address(m));
        for (uint256 i; i < 10; i++) { coin.mint(all[i], 1e9); bal[all[i]] = 1e9; coin.set(all[i], address(m), 1e9); allow[all[i]] = 1e9; }
        houses[0].seat(all[0], true); houses[0].manage(all[1], true); houses[1].manage(all[2], true);
        // two payees have ended all their plans so often that only a few more are left to them
        for (uint256 i; i < 251; i++) { vm.prank(all[5]); m.cancelAll(all[5]); vm.prank(all[8]); m.cancelAll(all[8]); }
        endings[all[5]] = 251; endings[all[8]] = 251;
    }

    // ---- time

    function days_(uint256 y, uint256 k) internal pure returns (uint256) {
        if (k == 2) return y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) ? 29 : 28;
        return k == 4 || k == 6 || k == 9 || k == 11 ? 30 : 31;
    }
    function walk() internal {
        while (vm.getBlockTimestamp() >= starts + days_(year, month) * 1 days) { starts += days_(year, month) * 1 days; count++; if (++month == 13) { month = 1; year++; } }
    }
    function to_(uint256 t) internal { if (t > vm.getBlockTimestamp()) { vm.warp(t); walk(); } }
    function time(uint8 k, uint256 x) public {
        uint256 now_ = vm.getBlockTimestamp(); uint256 next = starts + days_(year, month) * 1 days; k %= 10;
        if (k == 0) to_(now_ + x % 3 hours);
        else if (k == 1) to_(now_ + x % 9 days);
        else if (k == 2) to_(next - 1);
        else if (k == 3) to_(next);
        else if (k == 4) to_(starts + 21 days - 1);
        else if (k == 5) to_(starts + 21 days);
        else if (k == 6) to_(now_ + x % 40 days);
        else if (ids.length != 0) to_(entries[ids[x % ids.length]].at + 21 days - (k == 7 ? 1 : 0));
    }

    // ---- the coin and the wallets

    function wallet(uint8 k, uint8 who, uint256 x) public {
        address a = all[who % 10]; k %= 14; uint256 v;
        if (k == 0) { v = x % 1e9; coin.mint(a, v); bal[a] += v; }
        else if (k == 1) { v = x % (bal[a] + 1); coin.burn(a, v); bal[a] -= v; }
        else if (k < 5 && ids.length != 0) {
            // enough for one month of a plan and not for the next, or one coin short of that
            Entry storage e = entries[ids[x % ids.length]]; v = e.amount - (x >> 200) % 2;
            if (k == 2) { coin.set(e.payer, address(m), v); allow[e.payer] = v; }
            else if (bal[e.payer] > v) { coin.burn(e.payer, bal[e.payer] - v); bal[e.payer] = v; }
        } else { coin.mint(a, 1e9); bal[a] += 1e9; coin.set(a, address(m), 1e10); allow[a] = 1e10; }
    }
    function weather(uint8 k, uint8 who) public {
        k %= 8; address a = all[who % 11];
        if (k == 0) { paused = true; coin.pause(true); }
        else if (k < 3) { listed[a] = true; coin.list(a, true); }
        else if (k == 3) { listed[a] = false; coin.list(a, false); }
        else { paused = false; coin.pause(false); for (uint256 i; i < 11; i++) { listed[all[i]] = false; coin.list(all[i], false); } }
    }
    function goes(address f, address t, uint256 v) internal view returns (bool) { return !paused && !listed[address(m)] && !listed[f] && !listed[t] && v <= bal[f] && v <= allow[f]; }
    function move(address f, address t, uint256 v) internal { bal[f] -= v; allow[f] -= v; bal[t] += v; }

    // ---- the companies

    function people(uint8 k, uint8 h, uint8 who, bool on) public {
        House c = houses[h % 2]; Till t = tills[h % 2]; address a = all[who % 10]; k %= 8;
        if (k < 2) c.seat(a, on); else if (k < 4) c.manage(a, on);
        else if (k == 4) c.behave(who % 6); else if (k == 5) t.behave(who % 7);
        else if (k == 6) t.name(on ? a : address(0));
        else { c.behave(0); t.behave(0); t.name(address(houses[(uint256(h) + who) % 2])); }
    }
    /// The company a payee speaks for at this moment, by the rule of the terms: exactly one address.
    function companyOf(address to) internal view returns (address) {
        for (uint256 i; i < 2; i++) if (to == address(tills[i]) && tills[i].manner() == 0) return tills[i].named();
        return address(0);
    }
    function ofHouse(address c, address who) internal view returns (bool) {
        for (uint256 i; i < 2; i++) if (c == address(houses[i])) {
            uint8 k = houses[i].manner();
            if (k == 1 || k == 4) return false;
            return ((k == 0 || k == 5) && houses[i].seated(who)) || houses[i].manages(who);
        }
        return false;
    }
    function mayTake(address to, address who) internal view returns (bool) { return to != address(0) && (who == to || ofHouse(companyOf(to), who)); }
    function mayEnd(address to, address who) internal view returns (bool) { return to != address(0) && (who == to || who == companyOf(to)); }

    // ---- what a call has to leave in the logs

    bytes32 told;
    uint256 tellings;
    function tell(bytes memory x) internal { told = keccak256(abi.encode(told, x)); tellings++; }
    function heard(string memory what) internal {
        Vm.Log[] memory g = vm.getRecordedLogs(); bytes32 h; uint256 n;
        for (uint256 i; i < g.length; i++) { if (g[i].topics[0] == FiatLogic.Approval.selector) continue; h = keccak256(abi.encode(h, abi.encode(g[i].emitter, g[i].topics, g[i].data))); n++; }
        assertEq(n, tellings, string.concat(what, ": how many logs")); assertEq(h, told, string.concat(what, ": the logs in their order"));
        told = 0; tellings = 0;
    }
    function w(address a) internal pure returns (bytes32) { return bytes32(uint256(uint160(a))); }
    function l1(address at, bytes32 a, bytes32 b, bytes memory d) internal { bytes32[] memory t = new bytes32[](2); (t[0], t[1]) = (a, b); tell(abi.encode(at, t, d)); }
    function tellPayment(bytes32 id, Entry storage e) internal {
        bytes32[] memory t = new bytes32[](3); (t[0], t[1], t[2]) = (FiatLogic.Transfer.selector, w(e.payer), w(e.to)); tell(abi.encode(address(coin), t, abi.encode(e.amount)));
        l1(address(m), Monthly.Charged.selector, id, abi.encode(calendar()));
    }
    function calendar() internal view returns (uint256) { return year * 12 + month - 1; }
    function call_(address by, bytes memory d) internal returns (bool ok, bytes memory out) { vm.recordLogs(); vm.prank(by); (ok, out) = address(m).call{gas: 40e6}(d); }
    function refusal(bytes memory out, bytes4 want, string memory what) internal { assertEq(bytes4(out), want, what); tellings = 0; told = 0; did["refused"]++; }

    // ---- opening

    struct Ask { address by; address to; uint96 amount; uint8 months; bytes32 salt; bytes32 id; bytes d; uint256 before; }
    function open(uint8 who, uint8 whom, uint96 amount, uint8 months, uint256 x) public {
        Ask memory q; q.by = all[who % 10]; q.to = all[whom % 11]; if (whom >= 250) q.to = address(0);
        q.amount = uint96(1 + amount % 2e8); q.months = 1 + months % 12; q.salt = bytes32(x % 100);
        if (x >> 8 & 31 == 0) q.amount = 0; if (x >> 8 & 31 == 1) q.months = 0; if (x >> 8 & 31 == 2) q.months = uint8(13 + (x >> 16) % 243); if (x >> 8 & 31 == 3) q.amount = type(uint96).max;
        q.id = keccak256(abi.encode(q.by, q.salt)); q.before = allow[q.by];
        q.d = abi.encodeCall(m.open, (q.salt, q.to, q.amount, q.months));
        if (who % 10 < 6 && x >> 13 & 1 == 1) signed(q, keys[who % 10], x >> 32);
        bool odd = q.to == address(0) || q.to == address(m) || q.to == q.by || q.amount == 0 || q.months == 0 || q.months > 12;
        bool used = entries[q.id].payer != address(0);
        bool good = !odd && !used && goes(q.by, q.to, q.amount);
        if (good) {
            entries[q.id] = Entry(q.by, q.to, q.amount, q.months, count, 1, vm.getBlockTimestamp(), false); ids.push(q.id);
            bytes32[] memory t = new bytes32[](4); (t[0], t[1], t[2], t[3]) = (Monthly.Opened.selector, q.id, w(q.by), w(q.to));
            tell(abi.encode(address(m), t, abi.encode(q.amount, calendar(), calendar() + q.months - 1)));
            tellPayment(q.id, entries[q.id]); move(q.by, q.to, q.amount);
        }
        (bool ok, bytes memory out) = call_(q.by, q.d);
        assertEq(ok, good, "opening");
        if (!ok) { allow[q.by] = q.before; did["not opened"]++; if (odd) refusal(out, Monthly.BadTerms.selector, "bad terms"); else if (used) refusal(out, Monthly.Used.selector, "a used name"); return; }
        assertEq(abi.decode(out, (bytes32)), q.id, "the name"); heard("opening"); did["opened"]++;
    }
    /// With a signed permission: good, expired, forged, or handed in by somebody else before.
    function signed(Ask memory q, uint256 key, uint256 x) internal {
        uint256 value = x % 3 == 0 ? q.amount : uint256(q.amount) * q.months; uint256 until = x % 7 == 0 ? vm.getBlockTimestamp() - 1 : vm.getBlockTimestamp();
        (uint8 v, bytes32 r, bytes32 s) = vm.sign(x % 5 == 0 ? key + 1 : key, coin.digest(q.by, address(m), value, until));
        bool good = !paused && x % 7 != 0 && x % 5 != 0;
        if (good) allow[q.by] = value;
        if (good && x % 11 == 0) { coin.permit(q.by, address(m), value, until, v, r, s); q.before = value; }
        q.d = abi.encodeCall(m.openWithPermit, (q.salt, q.to, q.amount, q.months, value, until, v, r, s));
    }

    // ---- taking

    /// A list as somebody would write it: plans of one payee, or of anyone, some of them twice.
    function list(uint256 x) internal view returns (bytes32[] memory l, address to) {
        l = new bytes32[](x % 13); if (ids.length == 0) return (new bytes32[](0), all[0]);
        to = entries[ids[(x >> 8) % ids.length]].to; uint256 n;
        for (uint256 i; i < l.length * 4 && n < l.length; i++) {
            bytes32 id = ids[uint256(keccak256(abi.encode(x, i))) % ids.length];
            if (entries[id].to == to || (x >> 16) % 6 == 0) l[n++] = id;
        }
        if (n != 0 && (x >> 24) % 40 == 0) l[n - 1] = bytes32(x);
        assembly { mstore(l, n) }
    }
    function comer(address to, uint256 x) internal view returns (address) {
        if (x % 5 == 0) return all[(x >> 8) % 10];
        if (x % 5 < 3) return to;
        for (uint256 i; i < 10; i++) { address a = all[((x >> 8) + i) % 10]; if (a != to && mayTake(to, a)) return a; }
        return to;
    }
    function owed(Entry storage e) internal view returns (bool) {
        uint256 k = count - e.born; return !e.over && k < e.months && e.paid >> k & 1 == 0 && vm.getBlockTimestamp() - e.at >= 21 days;
    }
    function charge(uint256 x, uint256 y) public {
        (bytes32[] memory l, address to) = list(x); address by = comer(to, y); bool good = true; uint256 want;
        for (uint256 i; i < l.length; i++) good = good && mayTake(entries[l[i]].to, by);
        if (good) for (uint256 i; i < l.length; i++) {
            Entry storage e = entries[l[i]];
            // from the 22nd nobody still has to wait for the day of the month before
            if (!e.over && count > e.born && count - e.born < e.months && e.paid >> (count - e.born) & 1 == 0 && vm.getBlockTimestamp() >= starts + 21 days) assertTrue(owed(e), "due from the 22nd");
            if (!owed(e)) { did["passed over"]++; continue; }
            if (goes(e.payer, e.to, e.amount)) { move(e.payer, e.to, e.amount); e.paid |= 1 << (count - e.born); e.at = vm.getBlockTimestamp(); want += e.amount; tellPayment(l[i], e); did["taken"]++; }
            else { l1(address(m), Monthly.Missed.selector, l[i], abi.encode(calendar())); did["missed"]++; }
        }
        (bool ok, bytes memory out) = call_(by, abi.encodeCall(m.charge, (l)));
        assertEq(ok, good, "who takes"); if (!ok) return refusal(out, Monthly.NotAllowed.selector, "taking what is another's");
        assertEq(abi.decode(out, (uint256)), want, "the sum"); heard("taking");
    }
    /// Everybody comes for all of theirs.
    function harvest(uint256 x) public { for (uint256 i; i < 6; i++) { uint256 k = uint256(keccak256(abi.encode(x, i))); charge(k - k % 13 + 12, 1); } }

    // ---- ending

    function cancel(uint256 x, uint256 y) public {
        (bytes32[] memory l, address to) = list(x); if (l.length > 2 && y % 4 != 0) assembly { mstore(l, 1) }
        address by = y % 3 == 0 || l.length == 0 ? comer(to, y >> 8) : y % 3 == 1 ? all[(y >> 8) % 10] : entries[l[0]].payer; bool good = true;
        for (uint256 i; i < l.length; i++) good = good && ((by != address(0) && by == entries[l[i]].payer) || mayEnd(entries[l[i]].to, by));
        if (by == address(0)) return;
        (bool ok, bytes memory out) = call_(by, abi.encodeCall(m.cancel, (l)));
        assertEq(ok, good, "who ends"); if (!ok) return refusal(out, Monthly.NotAllowed.selector, "ending what is another's");
        // a plan that ended with all the others may be told to have ended once more, by itself
        for (uint256 i; i < l.length; i++) { Entry storage e = entries[l[i]]; if (!alone[l[i]]) { bytes memory d = abi.encode(by); l1(address(m), Monthly.Cancelled.selector, l[i], d); alone[l[i]] = true; } e.over = true; }
        heard("ending"); did["ended"]++;
    }
    mapping(bytes32 => bool) alone;
    /// The reader leaves, whatever the coin, the payee and the company are doing, for little gas.
    function leave(uint256 x) public {
        if (ids.length == 0) return; bytes32[] memory l = new bytes32[](1); l[0] = ids[x % ids.length]; Entry storage e = entries[l[0]];
        vm.prank(e.payer); m.cancel{gas: 40_000}(l); e.over = true; alone[l[0]] = true; did["left"]++;
    }
    function cancelAll(uint8 whom, uint256 y) public {
        address to = whom % 2 == 0 ? all[whom % 22 / 2] : whom % 4 == 1 ? all[5] : all[8]; address by = y % 3 == 0 ? all[(y >> 8) % 10] : y % 3 == 1 ? to : companyOf(to); if (by == address(0)) by = to;
        bool may = mayEnd(to, by); bool good = may && endings[to] < 255;
        (bool ok, bytes memory out) = call_(by, abi.encodeCall(m.cancelAll, (to))); assertEq(ok, good, "who ends all");
        if (!may) return refusal(out, Monthly.NotAllowed.selector, "ending all of another's");
        if (!ok) { assertEq(out, abi.encodeWithSignature("Panic(uint256)", 0x11), "no more endings"); did["no more endings"]++; return; }
        endings[to]++; for (uint256 i; i < ids.length; i++) if (entries[ids[i]].to == to) entries[ids[i]].over = true;
        l1(address(m), Monthly.AllCancelled.selector, w(to), abi.encode(by)); heard("ending all"); did["ended all"]++;
    }

    // ---- counting

    function check() public view {
        assertEq(m.monthOf(vm.getBlockTimestamp()), calendar(), "the calendar");
        for (uint256 i; i < 11; i++) { assertEq(coin.balanceOf(all[i]), bal[all[i]], "a wallet"); assertEq(coin.allowance(all[i], address(m)), allow[all[i]], "a permission"); }
        assertEq(bal[address(m)], 0, "the contract holds a coin");
        for (uint256 i; i < ids.length; i++) {
            Entry storage e = entries[ids[i]]; (address p, uint96 a, address t,, uint24 end,, uint8 r) = m.plans(ids[i]);
            assertEq(p, e.payer, "the reader"); assertEq(a, e.amount, "the amount"); assertEq(t, e.to, "the payee");
            assertEq(end == 0 || r != m.rounds(t), e.over, "ended"); if (end != 0) assertEq(end - e.born, 1970 * 12 + e.months - 1, "the last month");
        }
    }
    /// One move out of all, by a number.
    function step(uint256 x) external {
        uint256 k = x % 100; x = uint256(keccak256(abi.encode(x))); uint256 y = uint256(keccak256(abi.encode(x)));
        if (k < 22) open(uint8(x >> 8), uint8(x >> 16), uint96(x >> 32), uint8(x >> 24), y);
        else if (k < 50) charge(x, y); else if (k < 52) harvest(x); else if (k < 74) time(uint8(x), y);
        else if (k < 85) wallet(uint8(x), uint8(x >> 8), y); else if (k < 88) weather(uint8(x), uint8(x >> 8)); else if (k < 92) people(uint8(x), uint8(x >> 8), uint8(x >> 16), y % 2 == 0);
        else if (k < 95) cancel(x, y); else if (k < 97) leave(x); else if (x % 3 == 0) cancelAll(uint8(x >> 8), y);
        check();
    }
}

contract MonthlyMonthsTest is Test {
    Town town;
    function setUp() public {
        town = new Town(1798434000);
        targetContract(address(town));
        bytes4[] memory s = new bytes4[](10);
        (s[0], s[1], s[2], s[3], s[4]) = (town.open.selector, town.charge.selector, town.harvest.selector, town.time.selector, town.wallet.selector);
        (s[5], s[6], s[7], s[8], s[9]) = (town.weather.selector, town.people.selector, town.cancel.selector, town.leave.selector, town.cancelAll.selector);
        targetSelector(FuzzSelector(address(town), s));
    }

    /// forge-config: default.invariant.fail-on-revert = true
    function invariant_a_plan_pays_a_set_of_months_and_no_other() public view { town.check(); }

    /// forge-config: default.fuzz.runs = 20
    function testFuzz_a_long_game_from_any_day_until_the_year_2150(uint256 seed, uint256 begin) public {
        Town t = new Town(bound(begin, 1700000000, 5680281600));
        for (uint256 i; i < 300; i++) t.step(uint256(keccak256(abi.encode(seed, i))));
    }
}
