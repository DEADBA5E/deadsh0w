import SwiftUI

// The looks the hand can cue (the mockup's viz set) and the moments it can cue to.
struct LookOption: Identifiable, Hashable {
    let viz: String
    let patch: String
    var id: String { "\(viz)/\(patch)" }
    var display: String { "\(viz) · \(patch)" }
}

struct AnchorOption: Identifiable, Hashable {
    let anchor: Anchor
    var id: String { anchor.label }
    var label: String { anchor.label }
}

let looks: [LookOption] = [
    LookOption(viz: "loom", patch: "the look"),
    LookOption(viz: "landscape", patch: "cymatics"),
    LookOption(viz: "e8", patch: "the gate"),
    LookOption(viz: "sand", patch: "drift"),
    LookOption(viz: "clip", patch: "a film"),
]

let anchors: [AnchorOption] = [
    AnchorOption(anchor: .now),
    AnchorOption(anchor: .nextDrop),
    AnchorOption(anchor: .nextBuild),
    AnchorOption(anchor: .nextBreak),
    AnchorOption(anchor: .nextPhrase),
    AnchorOption(anchor: .bar(4)),
    AnchorOption(anchor: .bar(8)),
    AnchorOption(anchor: .bar(16)),
]

// The mockup's colors.
let accent = Color(red: 0.039, green: 0.518, blue: 1.0)
let panel = Color(red: 0.078, green: 0.078, blue: 0.078)
let panel2 = Color(red: 0.102, green: 0.102, blue: 0.102)
let dim = Color(red: 0.54, green: 0.54, blue: 0.54)
let green = Color(red: 0.19, green: 0.82, blue: 0.35)
let amber = Color(red: 1.0, green: 0.62, blue: 0.04)

func colorForViz(_ viz: String) -> Color {
    switch viz {
    case "sand": return Color(red: 0.84, green: 0.72, blue: 0.54)
    case "e8": return Color(white: 0.92)
    case "clip": return Color(white: 0.16)
    default: return accent
    }
}

struct ContentView: View {
    @StateObject private var client = HandClient()
    @State private var showCueSheet = false
    @State private var selectedLook = looks[0]
    @State private var selectedAnchor = anchors[0]

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                header
                onAir
                queue
                nowButton
                hands
                nextTrack
            }
            .padding(16)
        }
        .background(Color.black.ignoresSafeArea())
        .onAppear {
            client.start()
            if ProcessInfo.processInfo.arguments.contains("-uiWriteTest") {
                runWriteTest()
            }
        }
        .sheet(isPresented: $showCueSheet) { cueSheet }
    }

    /// A UI-test hook: when launched with `-uiWriteTest`, exercise the write
    /// path once the channel is up — queue a look, take it now, set the hands —
    /// so a screenshot and the desktop's state both show the phone wrote it.
    /// The buttons call the same `client.send` lines.
    private func runWriteTest() {
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.0) {
            guard client.connected else { return }
            client.send(.queue(Cue(action: .look(viz: "sand", patch: "drift"), anchor: .nextDrop)))
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) {
                client.send(.take)
                client.send(.shot("mid"))
                client.send(.band("high"))
                client.send(.opacity(0.5))
            }
        }
    }

    private var header: some View {
        HStack(alignment: .center, spacing: 10) {
            Text("DEADSHOW·hand")
                .font(.system(size: 15, weight: .bold))
                .tracking(2.5)
            Spacer()
            HStack(spacing: 6) {
                Circle()
                    .fill(client.connected ? green : amber)
                    .frame(width: 8, height: 8)
                Text(client.connected ? "on air" : "waiting")
                    .font(.caption2.monospaced())
                    .foregroundColor(dim)
            }
        }
    }

    private var onAir: some View {
        VStack(alignment: .leading, spacing: 8) {
            sectionLabel("on air")
            ZStack {
                RoundedRectangle(cornerRadius: 10)
                    .fill(onAirColor)
                VStack(spacing: 4) {
                    Text(onAirTitle)
                        .font(.system(size: 22, weight: .bold).monospaced())
                        .foregroundColor(.white)
                    if let patch = onAirPatch {
                        Text(patch)
                            .font(.caption.monospaced())
                            .foregroundColor(.white.opacity(0.7))
                    }
                }
            }
            .frame(height: 150)
            if let matched = client.state?.matched {
                Text("track · \(matched.title)")
                    .font(.caption2.monospaced())
                    .foregroundColor(dim)
            }
        }
    }

    private var queue: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                sectionLabel("queue")
                Spacer()
                Button { showCueSheet = true } label: {
                    Image(systemName: "plus.circle.fill")
                        .font(.title3)
                        .foregroundColor(accent)
                }
            }
            if let queue = client.state?.queue, !queue.isEmpty {
                ForEach(0..<queue.count, id: \.self) { index in
                    cueRow(queue[index])
                }
            } else {
                Text("nothing queued")
                    .font(.caption.monospaced())
                    .foregroundColor(dim)
                    .padding(.vertical, 6)
            }
        }
    }

    private func cueRow(_ cue: Cue) -> some View {
        HStack(spacing: 8) {
            Text(cue.anchor.label)
                .font(.caption.monospaced())
                .foregroundColor(accent)
            Image(systemName: "arrow.right")
                .font(.caption2)
                .foregroundColor(dim)
            Text(cue.action.viz ?? "blackout")
                .font(.caption.monospaced())
                .foregroundColor(.white)
            Spacer()
            if let patch = cue.action.patch {
                Text(patch)
                    .font(.caption.monospaced())
                    .foregroundColor(dim)
            }
        }
        .padding(10)
        .background(panel2)
        .cornerRadius(8)
    }

    private var nowButton: some View {
        Button {
            client.send(.take)
        } label: {
            Text("NOW")
                .font(.system(size: 22, weight: .heavy))
                .tracking(3)
                .frame(maxWidth: .infinity)
                .padding(.vertical, 16)
                .background(accent)
                .foregroundColor(.black)
                .cornerRadius(12)
        }
    }

    private var hands: some View {
        VStack(alignment: .leading, spacing: 10) {
            sectionLabel("hands")
            handRow(label: "SHOT", options: ["top", "mid", "off"]) {
                client.send(.shot($0))
            }
            handRow(label: "BAND", options: ["low", "high", "off"]) {
                client.send(.band($0))
            }
            HStack(spacing: 10) {
                Text("OPACITY")
                    .font(.caption2)
                    .tracking(1.2)
                    .foregroundColor(dim)
                    .frame(width: 56, alignment: .leading)
                Slider(value: opacityBinding, in: 0...1)
                    .tint(accent)
                Text("\(Int((client.state?.hands.opacity ?? 1.0) * 100))%")
                    .font(.caption.monospaced())
                    .foregroundColor(.white)
                    .frame(width: 40, alignment: .trailing)
            }
            Button { toggleBlackout() } label: {
                Text(isBlackout ? "BLACKOUT · ON" : "BLACKOUT")
                    .font(.caption.bold().monospaced())
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 8)
                    .background(isBlackout ? Color.red : panel2)
                    .foregroundColor(isBlackout ? .white : dim)
                    .cornerRadius(8)
            }
        }
    }

    private func handRow(label: String, options: [String], onSelect: @escaping (String) -> Void) -> some View {
        HStack(spacing: 6) {
            Text(label)
                .font(.caption2)
                .tracking(1.2)
                .foregroundColor(dim)
                .frame(width: 56, alignment: .leading)
            ForEach(options, id: \.self) { option in
                pad(option, selected: selectedValue(for: label) == option, onSelect: onSelect)
            }
            Spacer()
        }
    }

    private func pad(_ value: String, selected: Bool, onSelect: @escaping (String) -> Void) -> some View {
        Button { onSelect(value) } label: {
            Text(value)
                .font(.caption.monospaced())
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .background(selected ? accent : panel2)
                .foregroundColor(selected ? .black : dim)
                .cornerRadius(6)
        }
    }

    private func selectedValue(for label: String) -> String {
        switch label {
        case "SHOT": return client.state?.hands.shot ?? "off"
        case "BAND": return client.state?.hands.band ?? "off"
        default: return ""
        }
    }

    private var nextTrack: some View {
        VStack(alignment: .leading, spacing: 8) {
            sectionLabel("next track")
            if let matched = client.state?.matched {
                trackRow("on", matched)
            }
            if let next = client.state?.next {
                trackRow("next", next)
            }
            if client.state?.matched == nil && client.state?.next == nil {
                Text("no track matched")
                    .font(.caption.monospaced())
                    .foregroundColor(dim)
                    .padding(.vertical, 6)
            }
        }
    }

    private func trackRow(_ label: String, _ matched: Matched) -> some View {
        HStack(spacing: 8) {
            Text(label)
                .font(.caption.monospaced())
                .foregroundColor(label == "on" ? green : dim)
            Text(matched.title)
                .font(.caption.monospaced())
                .foregroundColor(.white)
                .lineLimit(1)
            Spacer()
            Text(matched.viz)
                .font(.caption.monospaced())
                .foregroundColor(accent)
        }
        .padding(10)
        .background(panel2)
        .cornerRadius(8)
    }

    private var cueSheet: some View {
        NavigationView {
            Form {
                Section("look") {
                    Picker("look", selection: $selectedLook) {
                        ForEach(looks) { Text($0.display).tag($0) }
                    }
                    .pickerStyle(.menu)
                }
                Section("when") {
                    Picker("when", selection: $selectedAnchor) {
                        ForEach(anchors) { Text($0.label).tag($0) }
                    }
                    .pickerStyle(.menu)
                }
                Button {
                    let cue = Cue(
                        action: .look(viz: selectedLook.viz, patch: selectedLook.patch),
                        anchor: selectedAnchor.anchor)
                    client.send(.queue(cue))
                    showCueSheet = false
                } label: {
                    Text("queue")
                        .frame(maxWidth: .infinity)
                        .font(.body.bold())
                }
            }
            .navigationTitle("cue a look")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("cancel") { showCueSheet = false }
                }
            }
        }
        .preferredColorScheme(.dark)
    }

    private func sectionLabel(_ text: String) -> some View {
        Text(text.uppercased())
            .font(.caption2)
            .tracking(1.5)
            .foregroundColor(dim)
    }

    private var onAirTitle: String {
        client.state?.onAir.viz ?? "BLACKOUT"
    }

    private var onAirPatch: String? {
        client.state?.onAir.patch
    }

    private var onAirColor: Color {
        guard let viz = client.state?.onAir.viz else { return .black }
        return colorForViz(viz)
    }

    private var isBlackout: Bool {
        (client.state?.hands.opacity ?? 1.0) <= 0.0
    }

    private func toggleBlackout() {
        client.send(.opacity(isBlackout ? 1.0 : 0.0))
    }

    private var opacityBinding: Binding<Double> {
        Binding(
            get: { Double(client.state?.hands.opacity ?? 1.0) },
            set: { client.send(.opacity(Float($0))) })
    }
}
