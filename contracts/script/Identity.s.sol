// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Script, console} from "forge-std/Script.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";

/// Monthly's identity from its compiled creation code and the one argument its constructor
/// takes on Ethereum mainnet, the address of USDC: the creation code, the initcode a deployer
/// is handed (the creation code with the argument behind it), and the code that stands at the
/// address afterwards, with the coin written into it. Prints the lines CODEHASH.md carries;
/// `identity.sh` compares them.
contract Identity is Script {
    address internal constant TOKEN = 0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48;

    function run() external {
        bytes memory creation = type(Monthly).creationCode;
        Monthly m = new Monthly(IERC20(TOKEN));
        console.log("creationCodeHash %s", vm.toString(keccak256(creation)));
        console.log("creationCodeSize %s", vm.toString(creation.length));
        console.log("token %s", vm.toString(TOKEN));
        console.log("initcodeHash %s", vm.toString(keccak256(abi.encodePacked(creation, abi.encode(TOKEN)))));
        console.log("runtimeCodeHash %s", vm.toString(address(m).codehash));
        console.log("runtimeCodeSize %s", vm.toString(address(m).code.length));
    }
}
