import Foundation
import Network

// MARK: - The show-state model, mirrored from the desktop's serde JSON.

/// A cue anchor: a moment named relative to the deck, or an absolute bar.
/// Serde serializes the unit variants as strings ("now", "next-drop", …) and
/// `Bar(n)` as a bare number.
enum Anchor: Equatable, Hashable {
    case now
    case nextDrop
    case nextBuild
    case nextBreak
    case nextPhrase
    case bar(UInt32)

    var label: String {
        switch self {
        case .now: return "now"
        case .nextDrop: return "next drop"
        case .nextBuild: return "next build"
        case .nextBreak: return "next break"
        case .nextPhrase: return "next phrase"
        case .bar(let n): return "bar \(n)"
        }
    }
}

extension Anchor: Codable {
    init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        if let name = try? container.decode(String.self) {
            switch name {
            case "now": self = .now
            case "next-drop": self = .nextDrop
            case "next-build": self = .nextBuild
            case "next-break": self = .nextBreak
            case "next-phrase": self = .nextPhrase
            default:
                throw DecodingError.dataCorruptedError(
                    in: container, debugDescription: "unknown anchor \(name)")
            }
        } else if let bar = try? container.decode(UInt32.self) {
            self = .bar(bar)
        } else {
            throw DecodingError.dataCorruptedError(
                in: container, debugDescription: "anchor must be a string or a bar number")
        }
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        switch self {
        case .now: try container.encode("now")
        case .nextDrop: try container.encode("next-drop")
        case .nextBuild: try container.encode("next-build")
        case .nextBreak: try container.encode("next-break")
        case .nextPhrase: try container.encode("next-phrase")
        case .bar(let n): try container.encode(n)
        }
    }
}

/// What a cue does when it fires (serde tags it by "kind").
enum Action: Equatable {
    case look(viz: String, patch: String)
    case blackout

    var viz: String? {
        if case .look(let viz, _) = self { return viz }
        return nil
    }

    var patch: String? {
        if case .look(_, let patch) = self { return patch }
        return nil
    }
}

extension Action: Codable {
    private enum CodingKeys: String, CodingKey { case kind, viz, patch }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(String.self, forKey: .kind) {
        case "look":
            self = .look(
                viz: try container.decode(String.self, forKey: .viz),
                patch: try container.decode(String.self, forKey: .patch))
        case "blackout":
            self = .blackout
        case let other:
            throw DecodingError.dataCorruptedError(
                forKey: .kind, in: container, debugDescription: "unknown action \(other)")
        }
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .look(let viz, let patch):
            try container.encode("look", forKey: .kind)
            try container.encode(viz, forKey: .viz)
            try container.encode(patch, forKey: .patch)
        case .blackout:
            try container.encode("blackout", forKey: .kind)
        }
    }
}

/// A queued cue: an action and the moment it fires at.
struct Cue: Equatable {
    let action: Action
    let anchor: Anchor
}

extension Cue: Codable {
    private enum CodingKeys: String, CodingKey { case action, anchor }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        action = try container.decode(Action.self, forKey: .action)
        anchor = try container.decode(Anchor.self, forKey: .anchor)
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(action, forKey: .action)
        try container.encode(anchor, forKey: .anchor)
    }
}

/// A matched track and its look.
struct Matched: Codable, Equatable {
    let title: String
    let viz: String
    let patch: String
}

/// The phone's hands: shot / band / opacity.
struct Hands: Codable, Equatable {
    let shot: String
    let band: String
    let opacity: Float
}

/// The show's state snapshot.
struct ShowState: Codable, Equatable {
    let onAir: Action
    let queue: [Cue]
    let matched: Matched?
    let next: Matched?
    let hands: Hands
    let position: Float

    enum CodingKeys: String, CodingKey {
        case onAir = "on_air"
        case queue, matched, next, hands, position
    }
}

/// One desktop → phone answer: `ok` plus the full state, flattened.
struct Response: Decodable {
    let ok: Bool
    let error: String?
    let state: ShowState

    enum CodingKeys: String, CodingKey {
        case ok, error
        case onAir = "on_air", queue, matched, next, hands, position
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        ok = try container.decode(Bool.self, forKey: .ok)
        error = try container.decodeIfPresent(String.self, forKey: .error)
        state = ShowState(
            onAir: try container.decode(Action.self, forKey: .onAir),
            queue: try container.decode([Cue].self, forKey: .queue),
            matched: try container.decodeIfPresent(Matched.self, forKey: .matched),
            next: try container.decodeIfPresent(Matched.self, forKey: .next),
            hands: try container.decode(Hands.self, forKey: .hands),
            position: try container.decode(Float.self, forKey: .position))
    }
}

/// One phone → desktop request (tagged by "op").
enum Request {
    case state
    case queue(Cue)
    case take
    case takeNow(Action)
    case shot(String)
    case band(String)
    case opacity(Float)
}

extension Request: Encodable {
    private enum CodingKeys: String, CodingKey { case op, cue, action, value }

    func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .state:
            try container.encode("state", forKey: .op)
        case .queue(let cue):
            try container.encode("queue", forKey: .op)
            try container.encode(cue, forKey: .cue)
        case .take:
            try container.encode("take", forKey: .op)
        case .takeNow(let action):
            try container.encode("take-now", forKey: .op)
            try container.encode(action, forKey: .action)
        case .shot(let value):
            try container.encode("shot", forKey: .op)
            try container.encode(value, forKey: .value)
        case .band(let value):
            try container.encode("band", forKey: .op)
            try container.encode(value, forKey: .value)
        case .opacity(let value):
            try container.encode("opacity", forKey: .op)
            try container.encode(value, forKey: .value)
        }
    }
}

// MARK: - The channel client: a TCP remote for the desktop show.

/// Talks to the desktop's hand channel (a newline-delimited JSON socket) and
/// publishes the show's state. The phone is a remote, never a web client.
final class HandClient: ObservableObject {
    @Published var state: ShowState?
    @Published var connected = false
    @Published var lastError: String?

    let host: String
    let port: UInt16

    private var connection: NWConnection?
    private let queue = DispatchQueue(label: "io.deadguild.deadsh0w.hand.client")
    private var buffer = Data()
    private var pollTimer: Timer?
    private var reconnectTimer: Timer?

    init(host: String = "127.0.0.1", port: UInt16 = 7399) {
        self.host = host
        self.port = port
    }

    func start() {
        connect()
    }

    func stop() {
        pollTimer?.invalidate()
        reconnectTimer?.invalidate()
        connection?.cancel()
        connection = nil
        connected = false
    }

    func send(_ request: Request) {
        guard connected, let connection else { return }
        guard let encoded = try? JSONEncoder().encode(request) else { return }
        var data = encoded
        data.append(0x0A)
        connection.send(content: data, completion: .contentProcessed { _ in })
    }

    private func connect() {
        guard let nwPort = NWEndpoint.Port(rawValue: port) else { return }
        let connection = NWConnection(
            host: NWEndpoint.Host(host), port: nwPort, using: .tcp)
        connection.stateUpdateHandler = { [weak self] state in
            DispatchQueue.main.async {
                switch state {
                case .ready:
                    self?.connected = true
                    self?.lastError = nil
                    self?.startPolling()
                    self?.receive()
                case .failed(let error):
                    self?.connected = false
                    self?.lastError = error.localizedDescription
                    self?.scheduleReconnect()
                case .waiting(let error):
                    self?.lastError = error.localizedDescription
                default:
                    break
                }
            }
        }
        connection.start(queue: queue)
        self.connection = connection
    }

    private func startPolling() {
        pollTimer?.invalidate()
        let timer = Timer(timeInterval: 0.5, repeats: true) { [weak self] _ in
            self?.send(.state)
        }
        RunLoop.main.add(timer, forMode: .common)
        pollTimer = timer
        send(.state)
    }

    private func scheduleReconnect() {
        guard reconnectTimer == nil else { return }
        let timer = Timer(timeInterval: 1.5, repeats: false) { [weak self] _ in
            self?.reconnectTimer = nil
            self?.connect()
        }
        RunLoop.main.add(timer, forMode: .common)
        reconnectTimer = timer
    }

    private func receive() {
        connection?.receive(
            minimumIncompleteLength: 1, maximumLength: 65536
        ) { [weak self] data, _, isComplete, error in
            guard let self else { return }
            if let data, !data.isEmpty {
                self.buffer.append(data)
                self.drainLines()
            }
            if isComplete || error != nil {
                DispatchQueue.main.async {
                    self.connected = false
                    if let error { self.lastError = error.localizedDescription }
                    self.scheduleReconnect()
                }
            } else {
                self.receive()
            }
        }
    }

    private func drainLines() {
        while let newline = buffer.firstIndex(of: 0x0A) {
            let line = buffer[buffer.startIndex..<newline]
            buffer.removeSubrange(buffer.startIndex...newline)
            if let response = try? JSONDecoder().decode(Response.self, from: line) {
                DispatchQueue.main.async {
                    self.state = response.state
                    self.lastError = response.error
                }
            }
        }
    }
}
