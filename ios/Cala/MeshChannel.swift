import Foundation
import Network
import Security

// Same wire protocol as Core's relay::Channel. The WebSocket carries TLS
// records only. Neither the broker nor the tunnel terminates the inner TLS.
struct RelayOffer: Codable {
    let origin: URL
    let route: String
    let certificate: Data

    func socket(_ base: URL?) throws -> URL {
        let url = base ?? origin
        guard var parts = URLComponents(url: url, resolvingAgainstBaseURL: false),
              parts.host != nil, parts.user == nil, parts.password == nil,
              parts.scheme == "https" || (parts.scheme == "http" &&
                  (base != nil || ["localhost","127.0.0.1","::1"].contains(parts.host ?? ""))),
              route.count == 64, route.allSatisfy({ $0.isHexDigit }),
              SecCertificateCreateWithData(nil, certificate as CFData) != nil else {
            throw HostError.message("Invalid Cala channel")
        }
        parts.scheme = parts.scheme == "https" ? "wss" : "ws"
        parts.path = base == nil ? "/dial/" + route : "/v1/pairing/channel"
        parts.query = nil
        parts.fragment = nil
        guard let result = parts.url else { throw HostError.message("Invalid Cala channel") }
        return result
    }
}

// A private URLSession per listener avoids mixing pins across devices.
private final class PinnedHost: NSObject, URLSessionDelegate, URLSessionTaskDelegate {
    let certificate: Data
    init(_ certificate: Data) { self.certificate = certificate }

    func urlSession(_ session: URLSession, didReceive challenge: URLAuthenticationChallenge,
                    completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        guard challenge.protectionSpace.host == "127.0.0.1",
              challenge.protectionSpace.authenticationMethod == NSURLAuthenticationMethodServerTrust,
              let trust = challenge.protectionSpace.serverTrust,
              let chain = SecTrustCopyCertificateChain(trust) as? [SecCertificate],
              let leaf = chain.first, SecCertificateCopyData(leaf) as Data == certificate else {
            completionHandler(.cancelAuthenticationChallenge,nil)
            return
        }
        completionHandler(.useCredential, URLCredential(trust: trust))
    }

    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
                    completionHandler: @escaping (URLRequest?) -> Void) { completionHandler(nil) }
}

final class MeshChannel {
    private let listener: NWListener
    private let sockets: URLSession
    let http: URLSession
    let destination: URL

    init(_ offer: RelayOffer, via: URL?) throws {
        let socket = try offer.socket(via)
        destination = socket
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        listener = try NWListener(using: parameters)
        let session = URLSession(configuration: .ephemeral, delegate: NoRedirect(), delegateQueue: nil)
        sockets = session
        http = URLSession(configuration: .ephemeral, delegate: PinnedHost(offer.certificate), delegateQueue: nil)
        listener.newConnectionHandler = { connection in
            let ws = session.webSocketTask(with: socket)
            connection.stateUpdateHandler = { state in
                switch state {
                case .cancelled, .failed: ws.cancel()
                default: break
                }
            }
            ws.resume()
            connection.start(queue: .global(qos: .userInitiated))
            Self.upload(connection, ws)
            Self.download(connection, ws)
        }
    }

    deinit {
        listener.cancel()
        sockets.invalidateAndCancel()
        http.invalidateAndCancel()
    }

    func start() async throws -> URL {
        let states = AsyncStream<NWListener.State> { events in
            listener.stateUpdateHandler = { events.yield($0) }
        }
        defer { listener.stateUpdateHandler = nil }
        listener.start(queue: .main)
        for await state in states {
            switch state {
            case .ready:
                guard let port = listener.port else { throw URLError(.cannotConnectToHost) }
                return URL(string:"https://127.0.0.1:\(port.rawValue)")!
            case .failed(let error), .waiting(let error): throw error
            case .cancelled: throw CancellationError()
            default: break
            }
        }
        throw CancellationError()
    }

    // One outstanding read and write in each direction provides backpressure.
    private static func upload(_ pipe: NWConnection, _ socket: URLSessionWebSocketTask) {
        pipe.receive(minimumIncompleteLength: 1, maximumLength: 16384) { data,_,done,error in
            guard let data, !data.isEmpty, error == nil else { pipe.cancel(); return }
            socket.send(.data(data)) { error in
                if done || error != nil { pipe.cancel() }
                else { upload(pipe,socket) }
            }
        }
    }

    private static func download(_ pipe: NWConnection, _ socket: URLSessionWebSocketTask) {
        socket.receive { message in
            guard case .success(.data(let bytes)) = message else { pipe.cancel(); return }
            pipe.send(content: bytes, completion: .contentProcessed { error in
                if error != nil { pipe.cancel() }
                else { download(pipe,socket) }
            })
        }
    }
}
