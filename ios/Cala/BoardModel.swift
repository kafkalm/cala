import Foundation

struct Executor: Codable, Identifiable, Hashable {
    let host_id: String
    let name: String?
    let available: Bool
    let paired: Bool
    var id: String { host_id }
    var label: String { (name ?? id).replacingOccurrences(of: ".local", with: "") }
    var prefix: String { "/v1/workspace/v2/hosts/" + id }
}
struct PhoneDirectory: Decodable {
    let targets: [Executor]
    let default_host: String
}
struct Space: Codable, Identifiable {
    let id: String
    let name: String
    let inspiration_id: String?
}
struct Project: Identifiable, Hashable {
    let owner: Executor
    let key: String
    let name: String
    var id: String { owner.id + "/" + key }
}

enum Lane: String, CaseIterable, Identifiable {
    case pending = "需要你", working = "工作中", done = "已完成"
    var id: Self { self }
}

struct Board: Codable {
    struct ProjectRow: Codable {
        let id, name: String
        let hostId: String?
    }
    struct Topic: Codable {
        let id, title, project_id, status: String
        let hostId: String?
        let attention: Attention?
        var lane: Lane {
            switch status {
            case "needs_you": .pending
            case "done": .done
            default: .working
            }
        }
    }
    struct Attention: Codable {
        let kind: String
        let title: String?
        let request_id: String?
    }
    struct Preview: Codable { let text: String? }
    struct Session: Codable { let agent: String? }
    struct Timing: Codable { let elapsed_ms: Int? }
    struct Job: Codable, Identifiable {
        let id, topic_id, title, status: String
        let attention: Attention?
        var preview: Preview?
        var timing: Timing?
        let session: Session?
        let unread_event: Int?
        let race_state: String?
        var agent: String { session?.agent?.capitalized ?? "Cala" }
    }
    let projects: [ProjectRow]
    let topics: [Topic]
    var tasks: [Job]
    let revision, progress_key: String?

    struct Change: Decodable {
        struct Patch: Decodable {
            struct Metrics: Decodable { let preview: Preview?; let timing: Timing? }
            let tasks: [String: Metrics]
        }
        let unchanged: Bool?
        let progress: Patch?
    }

    static func updated(_ data: Data, previous: Board?) throws -> Board {
        let decoder = JSONDecoder()
        if var board = previous {
            let change = try decoder.decode(Change.self, from: data)
            if change.unchanged == true { return board }
            if let patch = change.progress {
                for i in board.tasks.indices {
                    if let value = patch.tasks[board.tasks[i].id] {
                        board.tasks[i].timing = value.timing ?? board.tasks[i].timing
                        board.tasks[i].preview = value.preview ?? board.tasks[i].preview
                    }
                }
                return board
            }
        }
        return try decoder.decode(Board.self, from: data)
    }

    // Forwarded boards have JSON [host, id] keys. Writes always take the local ID.
    static func local(_ key: String, on owner: Executor) -> String? {
        guard key.first == "[" else { return key }
        guard let pair = try? JSONDecoder().decode([String].self, from: Data(key.utf8)),
              pair.count == 2, pair[0] == owner.id else { return nil }
        return pair[1]
    }

    func rows(on owner: Executor, inspiration: String?) -> ([Project], [TopicCard]) {
        let list = projects.compactMap { row -> Project? in
            guard row.hostId?.isEmpty != false || row.hostId == owner.id,
                  let key = Self.local(row.id, on: owner) else { return nil }
            return Project(owner: owner, key: key, name: key == inspiration ? "灵感" : row.name)
        }
        let byID = Dictionary(uniqueKeysWithValues: list.map { ($0.key, $0) })
        let grouped = Dictionary(grouping: tasks, by: \.topic_id)
        let cards = topics.compactMap { topic -> TopicCard? in
            guard topic.status != "archived", topic.hostId?.isEmpty != false || topic.hostId == owner.id,
                  let key = Self.local(topic.project_id, on: owner), let project = byID[key],
                  let id = Self.local(topic.id, on: owner) else { return nil }
            let jobs = grouped[topic.id] ?? []
            return TopicCard(project: project, key: id, topic: topic, jobs: jobs)
        }
        return (list, cards)
    }
}

struct TopicCard: Identifiable {
    let project: Project
    let key: String
    let topic: Board.Topic
    let jobs: [Board.Job]
    var id: String { project.owner.id + "/" + key }
    var primary: Board.Job? {
        if let request = topic.attention?.request_id,
           let job = jobs.first(where: { $0.attention?.request_id == request }) { return job }
        return jobs.first { $0.attention?.request_id != nil }
            ?? jobs.first { $0.status == "running" }
            ?? jobs.first { $0.unread_event != nil } ?? jobs.first
    }
    var summary: String {
        if let title = topic.attention?.title, !title.isEmpty { return title }
        if let text = primary?.preview?.text, !text.isEmpty { return text }
        if let job = primary, job.title != topic.title { return job.title }
        return topic.lane.rawValue
    }
    func route(_ job: Board.Job) -> ConversationRoute? {
        guard let task = Board.local(job.id, on: project.owner) else { return nil }
        return ConversationRoute(project: project, topic: key, task: task, title: job.title, agent: job.agent)
    }
}

struct ConversationRoute: Hashable, Identifiable {
    let project: Project
    let topic, task, title, agent: String
    var id: String { project.owner.id + "/" + task }
    var prefix: String { project.owner.prefix + "/tasks/" + task }
}
