// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

/// What the compiled code of Monthly does, written down again from its instructions: one
/// entry, words of calldata read by hand, words of storage composed by hand. It shares no function
/// and no type with the source, so that the two can be held against each other.
contract Reading {
    uint256 immutable coin;
    uint256 constant A = (1 << 160) - 1;
    uint256 constant M = (1 << 24) - 1;
    uint256 constant T = (1 << 40) - 1;

    constructor(address c) { coin = uint160(c); }

    fallback() external payable {
        if (msg.value != 0 || msg.data.length < 4) no();
        uint256 s = arg(0) >> 224;
        if (s == 0x2bc175ab) {
            need(288); narrow(1, 160); narrow(2, 96); narrow(3, 8); narrow(6, 8);
            if (address(uint160(coin)).code.length == 0) no();
            (bool ok,) = address(uint160(coin)).call(abi.encodeWithSelector(0xd505accf, uint256(uint160(msg.sender)), uint256(uint160(address(this))), word(4), word(5), word(6), word(7), word(8)));
            ok;
            give(open(word(0), word(1), word(2), word(3)));
        }
        if (s == 0xf8fe4493) { need(128); narrow(1, 160); narrow(2, 96); narrow(3, 8); give(open(word(0), word(1), word(2), word(3))); }
        if (s == 0xd66062ee) charge();
        if (s == 0xbdccc3f4) cancel();
        if (s == 0x97e8f717) { need(32); narrow(0, 160); cancelAll(word(0)); }
        if (s == 0x60b127eb) { need(32); narrow(0, 160); give(get(at(word(0), 1)) & 255); }
        if (s == 0x7f819629) { need(32); give(month(word(0))); }
        if (s == 0xc5104d25) { need(64); narrow(0, 160); give(at(word(0), word(1))); }
        if (s == 0xaa4f2653) {
            need(32);
            uint256 k = at(word(0), 0);
            (uint256 x, uint256 y) = (get(k), get(k + 1));
            out(abi.encode(x & A, x >> 160, y & A, y >> 160 & M, y >> 184 & M, y >> 208 & T, y >> 248));
        }
        if (s == 0x92c6979e) give(12);
        if (s == 0xfc0c546a) give(coin);
        if (s == 0xfda068cf) give(1814400);
        no();
    }

    function open(uint256 salt, uint256 to, uint256 amount, uint256 months) private returns (uint256 id) {
        uint256 who = uint160(msg.sender);
        if (to == 0 || to == uint160(address(this)) || to == who || amount == 0 || months == 0 || months > 12) fail(0x8dc59921);
        id = at(who, salt);
        uint256 k = at(id, 0);
        if (get(k) & A != 0) fail(0x31a496a3);
        uint256 first = month(block.timestamp);
        uint256 end = first + months;
        if (end > M) panic();
        end--;
        put(k, who | amount << 160);
        put(k + 1, to | first << 160 | end << 184 | (block.timestamp & T) << 208 | (get(at(to, 1)) & 255) << 248);
        bytes memory d = abi.encode(amount, first, end);
        assembly { log4(add(d, 32), 96, 0x428d37d7b2d4b0abf0eb8b9249617fcac78d109eb8cd0e895ce770dca1a22c95, id, who, to) }
        (bool ok, bytes memory r) = address(uint160(coin)).call(abi.encodeWithSelector(0x23b872dd, who, to, amount));
        if (!ok) back(r);
        if (r.length < 32 || first32(r) > 1) no();
        if (first32(r) == 0) fail(0x0d7d0e0f);
        mark(0x1acf103236c1f9ea218f4f6eb7e6699cf96b9bc3403fe19e4e0792545cfaf613, id, first);
    }

    function charge() private {
        (uint256 p, uint256 n) = list();
        uint256 m = month(block.timestamp);
        uint256 known;
        uint256 sum;
        for (uint256 i; i < n; i++) {
            uint256 id = arg(p + 32 * i);
            uint256 k = at(id, 0);
            uint256 y = get(k + 1);
            uint256 to = y & A;
            if (to != known || to == 0) {
                if (!comes(to)) fail(0x3d693ada);
                known = to;
            }
            if (m <= y >> 160 & M || m > y >> 184 & M || block.timestamp < (y >> 208 & T) + 1814400 || y >> 248 != get(at(to, 1)) & 255) continue;
            uint256 kept = ~(M << 160 | T << 208);
            put(k + 1, y & kept | m << 160 | (block.timestamp & T) << 208);
            uint256 x = get(k);
            (bool ok, bytes memory r) = address(uint160(coin)).call(abi.encodeWithSelector(0x23b872dd, x & A, to, x >> 160));
            if (ok && (r.length < 32 || first32(r) > 1)) no();
            if (ok && first32(r) == 1) {
                sum += x >> 160;
                mark(0x1acf103236c1f9ea218f4f6eb7e6699cf96b9bc3403fe19e4e0792545cfaf613, id, m);
            } else {
                put(k + 1, get(k + 1) & kept | y & ~kept);
                mark(0x8860b7f8bd39c9adaff44e5040fd919e77e95f198571f00a1337745681032479, id, m);
            }
        }
        give(sum);
    }

    function cancel() private {
        (uint256 p, uint256 n) = list();
        for (uint256 i; i < n; i++) {
            uint256 id = arg(p + 32 * i);
            uint256 k = at(id, 0);
            if (uint160(msg.sender) != get(k) & A && !ends(get(k + 1) & A)) fail(0x3d693ada);
            uint256 y = get(k + 1);
            if (y >> 184 & M == 0) continue;
            put(k + 1, y & ~(M << 184));
            mark(0x37f7fee84bd656bac1447df96e3014d8a7e8352e960e827b202efad2f908ecd3, id, uint160(msg.sender));
        }
        out("");
    }

    function cancelAll(uint256 to) private {
        if (!ends(to)) fail(0x3d693ada);
        uint256 v = get(at(to, 1));
        if (v & 255 == 255) panic();
        put(at(to, 1), v + 1);
        mark(0xa27588d8576afa2e818341b7b55595e91dc44d5207fa5e65d1b5083f0c6468e3, to, uint160(msg.sender));
        out("");
    }

    function comes(uint256 to) private view returns (bool) {
        if (uint160(msg.sender) == to) return true;
        uint256 c = company(to);
        return c != 0 && (yes(c, 0xc3d073ff, 32) || yes(c, 0x7f41826b, 128));
    }
    function ends(uint256 to) private view returns (bool) {
        if (uint160(msg.sender) == to) return true;
        uint256 c = company(to);
        return c != 0 && c == uint160(msg.sender);
    }
    function company(uint256 to) private view returns (uint256) {
        if (address(uint160(to)).code.length == 0) return 0;
        (bool ok, bytes memory r) = address(uint160(to)).staticcall(hex"6904c94d");
        if (!ok || r.length != 32 || first32(r) > A) return 0;
        return first32(r);
    }
    function yes(uint256 c, uint32 s, uint256 least) private view returns (bool) {
        (bool ok, bytes memory r) = address(uint160(c)).staticcall(abi.encodeWithSelector(bytes4(s), uint256(uint160(msg.sender))));
        return ok && r.length >= least && first32(r) == 1;
    }

    function month(uint256 t) private pure returns (uint256) {
        unchecked {
            uint256 z = t / 86400 + 719468;
            uint256 d = z % 146097;
            uint256 y = (d + d / 36524 - d / 1460 - d / 146096) / 365;
            uint256 q = d + y / 100 - 365 * y - y / 4;
            return (12 * (y + 400 * (z / 146097)) + (5 * q + 2) / 153 + 2) & M;
        }
    }

    function list() private pure returns (uint256 p, uint256 n) {
        need(32);
        uint256 o = word(0);
        if (o > type(uint64).max || o + 36 > msg.data.length) no();
        n = arg(4 + o);
        if (n > type(uint64).max || o + 36 + 32 * n > msg.data.length) no();
        p = o + 36;
    }
    function arg(uint256 p) private pure returns (uint256 v) { assembly { v := calldataload(p) } }
    function word(uint256 i) private pure returns (uint256) { return arg(4 + 32 * i); }
    function need(uint256 n) private pure { if (msg.data.length < 4 + n) no(); }
    function narrow(uint256 i, uint256 bits) private pure { if (word(i) >> bits != 0) no(); }
    function at(uint256 a, uint256 b) private pure returns (uint256) { return uint256(keccak256(abi.encode(a, b))); }
    function get(uint256 k) private view returns (uint256 v) { assembly { v := sload(k) } }
    function put(uint256 k, uint256 v) private { assembly { sstore(k, v) } }
    function mark(uint256 what, uint256 a, uint256 v) private { assembly { mstore(0, v) log2(0, 32, what, a) } }
    function first32(bytes memory r) private pure returns (uint256 v) { assembly { v := mload(add(r, 32)) } }
    function out(bytes memory r) private pure { assembly { return(add(r, 32), mload(r)) } }
    function give(uint256 v) private pure { out(abi.encode(v)); }
    function back(bytes memory r) private pure { assembly { revert(add(r, 32), mload(r)) } }
    function no() private pure { back(""); }
    function fail(uint32 e) private pure { back(abi.encodeWithSelector(bytes4(e))); }
    function panic() private pure { back(abi.encodeWithSelector(0x4e487b71, uint256(17))); }
}
