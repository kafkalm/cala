import Foundation

// Only small control messages cross into Rust. URLSession, TLS and Keychain
// stay native and keep working without a background Core process.
enum CalaMesh {
    struct Resolution: Decodable {
        let lookup: String?
        let invitation: String?
        let error: String?
    }
    struct Invitation: Decodable {
        let host: String
        let local: URL
        let remote: URL?
        let code: String
    }
    enum Path: String, Decodable { case lan, tunnel, relay }
    struct Route: Decodable {
        let host: String
        let path: String
    }
    struct Table: Decodable {
        let listing: String
        let routes: [String: [String]]
        let defaultHost: String
    }
    struct Discovery: Decodable {
        struct Introduction: Decodable {
            let host_id: String
            let name: String?
        }
        let listing: String
        let changed: Bool
        let subject: String?
        let keep: Set<String>
        let introduce: [Introduction]
    }

    private static func call(_ input: [String: Any]) throws -> Data {
        let json = try JSONSerialization.data(withJSONObject: input)
        return try String(decoding: json, as: UTF8.self).withCString { pointer in
            guard let result = cala_mesh_call(pointer) else {
                throw HostError.message("Invalid Cala Mesh response")
            }
            defer { cala_mesh_free(result) }
            return Data(bytes: result, count: strlen(result))
        }
    }

    static func resolve(_ text: String) throws -> Resolution {
        try JSONDecoder().decode(Resolution.self, from: call(["op":"resolve", "text":text]))
    }

    static func invitation(_ text: String) throws -> Invitation {
        try JSONDecoder().decode(Invitation.self, from: call(["op":"invitation", "text":text]))
    }

    static func paths(cellular: Bool, tunnel: Bool, relay: Bool) throws -> [Path] {
        try JSONDecoder().decode([Path].self, from: call([
            "op":"paths", "cellular":cellular, "tunnel":tunnel, "relay":relay
        ]))
    }

    static func plan(_ path: String, table: Table?, fallback: String, failed: Set<String>) throws -> [Route] {
        try JSONDecoder().decode([Route].self, from: call([
            "op":"route", "path":path, "routes":table?.routes ?? [:],
            "default":table?.defaultHost ?? fallback, "failed":Array(failed)
        ]))
    }

    static func retry(_ method: String, sent: Bool, status: Int? = nil) throws -> Bool {
        try JSONDecoder().decode(Bool.self, from: call([
            "op":"retry", "method":method, "sent":sent, "status":status as Any
        ]))
    }

    static func discover(_ data: Data, subject: String?, saved: [String]) throws -> Discovery {
        try JSONDecoder().decode(Discovery.self, from: call([
            "op":"discover", "listing":String(decoding:data, as:UTF8.self),
            "subject":subject as Any, "saved":saved
        ]))
    }

    static func merge(_ entries: [[String: Any]]) throws -> Table {
        try JSONDecoder().decode(Table.self, from: call(["op":"merge", "entries":entries]))
    }
}
