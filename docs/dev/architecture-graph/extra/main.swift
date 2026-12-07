import Foundation

let client = try Client.open(path: CommandLine.arguments[1], locale: "en-US")
withExtendedLifetime(client) { print("Opened fresh native client database") }
