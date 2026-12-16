import Foundation
import Security
import Network

struct PairingRecord: Codable {
    let hostID: String
    let localURL: URL
    let remoteURL: URL?
    let deviceID: String
    let token: String
}

enum HostError: LocalizedError {
    case message(String)
    var errorDescription: String? { if case .message(let value) = self { return value }; return nil }
}

// Redirects must never forward a paired device's credentials to another host.
final class NoRedirect: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) { completionHandler(nil) }
}

@MainActor
final class MobileHost {
    private var record: PairingRecord?
    private let pairServices: [URL]
    private var endpoint: URL?
    private var cellular = false
    private let monitor = NWPathMonitor()
    private let delegate = NoRedirect()
    private lazy var session = URLSession(configuration: .ephemeral, delegate: delegate, delegateQueue: nil)
    private let key: [String: Any] = [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: "now.cala.mobile", kSecAttrAccount as String: "paired-host"]
    var paired: Bool { record != nil }

    var cacheScope: String {
        guard let record else { return "" }
        return (try? JSONEncoder().encode([record.hostID, record.deviceID]).base64EncodedString()) ?? ""
    }

    init(pairService: URL? = ProcessInfo.processInfo.environment["CALA_PAIR_URL"].flatMap(URL.init(string:))) {
        pairServices = pairService.map { [$0] } ?? [URL(string: "https://cala.now")!, URL(string: "https://cala.net.cn")!]
        var query = key
        query[kSecReturnData as String] = true
        var data: CFTypeRef?
        if SecItemCopyMatching(query as CFDictionary, &data) == errSecSuccess, let data = data as? Data {
            record = try? JSONDecoder().decode(PairingRecord.self, from: data)
        }
        monitor.pathUpdateHandler = { [weak self] path in
            Task { @MainActor in self?.cellular = path.usesInterfaceType(.cellular); self?.reconnect() }
        }
        monitor.start(queue: DispatchQueue(label: "now.cala.network"))
    }

    deinit { monitor.cancel() }

    func reconnect() { endpoint = nil }

    private func save(_ value: PairingRecord) throws {
        let data = try JSONEncoder().encode(value)
        var status = SecItemUpdate(key as CFDictionary, [kSecValueData as String: data] as CFDictionary)
        if status == errSecItemNotFound {
            var item = key
            item[kSecValueData as String] = data
            item[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            status = SecItemAdd(item as CFDictionary, nil)
        }
        guard status == errSecSuccess else { throw HostError.message("无法保存配对：\(status)") }
        record = value
    }

    private func send(_ base: URL, path: String, method: String = "GET", body: Any? = nil, token: String? = nil, key: String? = nil, timeout: TimeInterval = 15) async throws -> (Data, HTTPURLResponse) {
        guard path.hasPrefix("/"), !path.hasPrefix("//"), let url = URL(string: path, relativeTo: base)?.absoluteURL,
              url.scheme == base.scheme, url.host == base.host, url.port == base.port else { throw HostError.message("Invalid API path") }
        var request = URLRequest(url: url)
        request.httpMethod = method
        request.timeoutInterval = timeout
        request.cachePolicy = .reloadIgnoringLocalCacheData
        if let token { request.setValue("Bearer " + token, forHTTPHeaderField: "Authorization") }
        if let key { request.setValue(key, forHTTPHeaderField: "Idempotency-Key") }
        if let body, !(body is NSNull) {
            request.httpBody = try JSONSerialization.data(withJSONObject: body)
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        let (data, response) = try await session.data(for: request)
        guard let response = response as? HTTPURLResponse else { throw HostError.message("Invalid host response") }
        return (data, response)
    }

    private func identity(_ url: URL) async throws -> String {
        let (data, response) = try await send(url, path: "/v1/pairing/host", timeout: 3)
        guard response.statusCode == 200, let object = try JSONSerialization.jsonObject(with: data) as? [String: Any], let id = object["host_id"] as? String else { throw HostError.message("无法识别 Cala 主机") }
        return id
    }

    private func selectEndpoint(_ record: PairingRecord) async throws -> URL {
        let candidates = cellular ? [record.remoteURL, record.localURL] : [record.localURL, record.remoteURL]
        for candidate in candidates.compactMap({ $0 }) {
            do {
                guard try await identity(candidate) == record.hostID else { continue }
                let (_, response) = try await send(candidate, path: "/health", token: record.token, timeout: 3)
                if response.statusCode == 401 { return candidate }
                if response.statusCode == 200 { return candidate }
            } catch { if Task.isCancelled { throw CancellationError() } }
        }
        throw HostError.message("暂时无法连接 Cala 主机")
    }

    private func connectedEndpoint(_ record: PairingRecord) async throws -> URL {
        if let endpoint { return endpoint }
        let url = try await selectEndpoint(record)
        endpoint = url
        return url
    }

    private func origin(_ text: String, remote: Bool = false) throws -> URL {
        guard let url = URL(string: text), let parts = URLComponents(url: url, resolvingAgainstBaseURL: false),
              parts.host != nil, parts.user == nil, parts.password == nil,
              remote ? parts.scheme == "https" : ["http", "https"].contains(parts.scheme ?? "") else { throw HostError.message("Invalid or expired pairing invite") }
        return url
    }

    func parseInvitation(_ text: String) throws -> (URL, URL?, String?, String) {
        let local: URL, remote: URL?, expected: String?, code: String
        if let object = try? JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any] {
            let payload = object["qr_payload"] as? [String: Any] ?? object
            // Version 2 adds a relay offer alongside the same LAN and HTTPS endpoints.
            guard let version = payload["version"] as? Int, [1, 2].contains(version),
                  let url = payload["local_url"] as? String, let value = payload["code"] as? String,
                  let hostID = payload["host_id"] as? String else { throw HostError.message("Invalid or expired pairing invite") }
            local = try origin(url)
            remote = try (payload["remote_url"] as? String).map { try origin($0, remote: true) }
            code = value; expected = hostID
        } else if let parts = URLComponents(string: text), parts.path == "/mobile", let fragment = parts.percentEncodedFragment,
                  let fields = URLComponents(string: "?" + fragment)?.queryItems,
                  let value = fields.first(where: { $0.name == "code" })?.value {
            var base = parts; base.path = ""; base.fragment = nil; base.query = nil
            local = try origin(fields.first(where: { $0.name == "local_url" })?.value ?? base.string ?? "")
            remote = try fields.first(where: { $0.name == "remote_url" })?.value.map { try origin($0, remote: true) }
            expected = fields.first(where: { $0.name == "host_id" })?.value
            code = value
        } else { throw HostError.message("Enter an eight-digit code") }
        return (local, remote, expected, code)
    }

    private func resolveInvitation(_ text: String) async throws -> (URL, URL?, String?, String) {
        let digits = text.filter { !$0.isWhitespace && $0 != "-" && $0 != "–" }
        guard digits.utf8.count == 8, digits.utf8.allSatisfy({ (48...57).contains($0) }) else {
            return try parseInvitation(text)
        }
        // Only lookup is repeatable. The host consumes the underlying invitation once.
        for service in pairServices {
            try Task.checkCancellation()
            guard let (data, response) = try? await send(service, path: "/v1/pair/resolve",
                                                         method: "POST", body: ["code": digits], timeout: 5) else { continue }
            switch response.statusCode {
            case 200: return try parseInvitation(String(decoding: data, as: UTF8.self))
            case 404: throw HostError.message("Code expired or not found")
            case 429: throw HostError.message("Too many attempts. Try again in a minute.")
            default: continue
            }
        }
        throw HostError.message("Cala Pair is unavailable. Try again.")
    }

    private func pair(_ text: String, name: String) async throws {
        let (local, remote, expected, code) = try await resolveInvitation(text)
        var selected: (URL, String)?
        for url in (cellular ? [remote, local] : [local, remote]).compactMap({ $0 }) {
            if let id = try? await identity(url), expected == nil || id == expected { selected = (url, id); break }
        }
        guard let (url, id) = selected else { throw HostError.message("Cannot reach the computer. Check your network.") }
        let (data, response) = try await send(url, path: "/v1/pairing/claim", method: "POST", body: ["code": code, "device_name": name])
        if response.statusCode == 401 { throw HostError.message("Invalid or expired pairing invite") }
        guard response.statusCode == 200, let result = try JSONSerialization.jsonObject(with: data) as? [String: Any], let token = result["token"] as? String, let deviceID = result["device_id"] as? String else { throw HostError.message("Connection failed") }
        try save(PairingRecord(hostID: id, localURL: local, remoteURL: remote, deviceID: deviceID, token: token))
        endpoint = url
    }

    func handle(_ body: [String: Any]) async throws -> [String: Any] {
        if body["op"] as? String == "pair" {
            try await pair(body["invitation"] as? String ?? "", name: body["deviceName"] as? String ?? "Cala iPhone")
            return ["scope": cacheScope, "status": 200, "mime": "application/json", "data": Data("{}".utf8).base64EncodedString()]
        }
        guard body["op"] as? String == "request", let record, let path = body["path"] as? String, path.hasPrefix("/v1/") else { throw HostError.message("请先配对 Cala 主机") }
        let url = try await connectedEndpoint(record)
        do {
            let (data, response) = try await send(url, path: path, method: body["method"] as? String ?? "GET", body: body["body"], token: record.token, key: body["key"] as? String, timeout: path == "/v1/pairing/code" ? 60 : 15)
            if response.statusCode == 401 && self.record?.deviceID == record.deviceID {
                SecItemDelete(key as CFDictionary); self.record = nil; reconnect()
            }
            return ["status": response.statusCode, "mime": response.value(forHTTPHeaderField: "Content-Type") ?? "application/json", "data": data.base64EncodedString()]
        } catch {
            // A lost write response is not retried: it may already have created a task.
            reconnect()
            throw error
        }
    }
}
