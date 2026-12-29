// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

/// The coin as far as Monthly meets it: a dollar behind a proxy that can be paused, that refuses
/// three listed parties (the caller, the payer, the payee), that answers true or reverts.
contract FiatLogic {
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;
    mapping(address => uint256) public nonces;
    mapping(address => bool) public listed;
    bool public paused;
    event Transfer(address indexed from, address indexed to, uint256 value);
    event Approval(address indexed owner, address indexed spender, uint256 value);

    modifier running() { require(!paused, "Pausable: paused"); _; }
    modifier unlisted(address a) { require(!listed[a], "Blacklistable: account is blacklisted"); _; }

    function pause(bool on) external { paused = on; }
    function list(address a, bool on) external { listed[a] = on; }
    function mint(address a, uint256 v) external { balanceOf[a] += v; }
    function burn(address a, uint256 v) external { balanceOf[a] -= v; }
    function set(address o, address s, uint256 v) external { allowance[o][s] = v; }
    function approve(address s, uint256 v) external running unlisted(msg.sender) unlisted(s) returns (bool) { allowance[msg.sender][s] = v; emit Approval(msg.sender, s, v); return true; }
    function digest(address o, address s, uint256 v, uint256 d) public view returns (bytes32) { return keccak256(abi.encode(o, s, v, nonces[o], d, address(this), block.chainid)); }
    function permit(address o, address s, uint256 v, uint256 d, uint8 vv, bytes32 r, bytes32 ss) external running {
        require(block.timestamp <= d, "FiatTokenV2: permit is expired");
        require(o != address(0) && ecrecover(digest(o, s, v, d), vv, r, ss) == o, "EIP2612: invalid signature");
        nonces[o]++; allowance[o][s] = v; emit Approval(o, s, v);
    }
    function transferFrom(address f, address t, uint256 v) external running unlisted(msg.sender) unlisted(f) unlisted(t) returns (bool) {
        require(v <= allowance[f][msg.sender], "ERC20: transfer amount exceeds allowance");
        require(t != address(0), "ERC20: transfer to the zero address");
        require(v <= balanceOf[f], "ERC20: transfer amount exceeds balance");
        balanceOf[f] -= v; balanceOf[t] += v; allowance[f][msg.sender] -= v; emit Transfer(f, t, v); return true;
    }
}
contract FiatCoin {
    bytes32 private constant AT = keccak256("org.zeppelinos.proxy.implementation");
    constructor(address logic) { bytes32 k = AT; assembly { sstore(k, logic) } }
    fallback() external {
        bytes32 k = AT;
        assembly {
            calldatacopy(0, 0, calldatasize())
            let ok := delegatecall(gas(), sload(k), 0, calldatasize(), 0, 0)
            returndatacopy(0, 0, returndatasize())
            switch ok case 0 { revert(0, returndatasize()) } default { return(0, returndatasize()) }
        }
    }
}
