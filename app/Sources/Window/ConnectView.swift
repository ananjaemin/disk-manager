import AppKit
import Kit
import SwiftUI

/// What a person enters to connect an AI. The engine tries it out and saves it, only when it works.
@MainActor @Observable
final class Connecting {
    enum Service: CaseIterable {
        case anthropic, openai, ollama, other

        var name: String { switch self { case .anthropic: "Anthropic"; case .openai: "OpenAI"; case .ollama: "Ollama"; case .other: t("Other") } }
        var symbol: String { switch self { case .anthropic: "sparkle"; case .openai: "circle.hexagongrid.fill"; case .ollama: "laptopcomputer"; case .other: "server.rack" } }
        /// The same in every theme, so a service is known by it. The last one takes the theme's.
        var color: NSColor? { switch self { case .anthropic: NSColor(hex: "#d56f4d"); case .openai: NSColor(hex: "#0e9474"); case .ollama: NSColor(hex: "#3d434d"); case .other: nil } }
        var url: String {
            switch self {
            case .anthropic: "https://api.anthropic.com/v1/messages"
            case .openai: "https://api.openai.com/v1/chat/completions"
            case .ollama: "http://127.0.0.1:11434/v1/chat/completions"
            case .other: ""
            }
        }
        /// Where a person makes a key.
        var keys: URL? {
            switch self {
            case .anthropic: URL(string: "https://platform.claude.com/settings/keys")
            case .openai: URL(string: "https://platform.openai.com/api-keys")
            default: nil
            }
        }

        /// Good enough for one sentence, and not the dearest. With Ollama, one that stays on this Mac.
        func usual(_ models: [String]) -> String? {
            let fits: (String) -> Bool = switch self {
            case .anthropic: { $0.contains("sonnet") }
            case .openai: { $0.contains("mini") }
            default: { !$0.contains("cloud") }
            }
            return models.first(where: fits) ?? models.first
        }
    }

    enum Step { case entering, looking, trying, connected }

    var service: Service { didSet { if service != oldValue { key = ""; startOver() } } }
    var address: String { didSet { if address != oldValue { startOver() } } }
    var key = "" { didSet { if key != oldValue { startOver() } } }
    var model: String
    /// What the AI offers. Nil until it was asked, empty when it has no list.
    var models: [String]?
    var problem: String?
    var step = Step.entering
    /// For pictures: calls nobody.
    var isExample = false

    private let now: Files.AI?
    private let engine = Engine()

    init(now: Files.AI?) {
        self.now = now
        service = now.map { now in Service.allCases.first { $0.url == now.url } ?? .other } ?? .anthropic
        address = now?.url ?? ""
        model = now?.model ?? ""
    }

    var url: String { service == .other ? address.trimmingCharacters(in: .whitespaces) : service.url }
    var isBusy: Bool { step == .looking || step == .trying }
    var keepsKey: Bool { now.map { $0.hasKey && $0.url == url } ?? false }
    /// The next step has what it needs.
    var isReady: Bool {
        if step != .entering || url.isEmpty { return false }
        return models == nil ? service == .ollama || service == .other || !key.isEmpty || keepsKey : !model.isEmpty
    }

    private func startOver() { (models, problem) = (nil, nil) }

    /// Looks for models without being asked, but never at an address that may be half typed.
    func lookAhead() async {
        guard !isExample, service != .other, models == nil, key.isEmpty || key.count > 20 else { return }
        try? await Task.sleep(for: .milliseconds(500))
        if !Task.isCancelled, models == nil, isReady { await look() }
    }

    func look() async {
        guard isReady else { return }
        (step, problem) = (.looking, nil)
        defer { step = .entering }
        do {
            let answer = try await engine.ai("models", url: url, key: key)
            problem = answer.problem?.shown
            if problem == nil, answer.models.isEmpty, service == .ollama { problem = t("Ollama has no models yet. Download one first.") }
            guard problem == nil else { return }
            models = answer.models
            if !answer.models.isEmpty, !answer.models.contains(model) { model = service.usual(answer.models) ?? "" }
        } catch { problem = error.localizedDescription }
    }

    func connect() async {
        guard isReady, models != nil else { return }
        (step, problem) = (.trying, nil)
        do { problem = try await engine.ai("connect", url: url, model: model, key: key).problem?.shown } catch { problem = error.localizedDescription }
        step = problem == nil ? .connected : .entering
        // Not needed any more.
        if step == .connected { key = "" }
    }

    func stop() { engine.stop() }
}

struct ConnectSheet: View {
    @Environment(\.palette) private var p
    @Bindable var entered: Connecting
    var theme: Theme
    var close: () -> Void
    @FocusState private var isTyping: Bool

    var body: some View {
        VStack(spacing: 0) {
            Link(service: entered.service, step: entered.step)
                .frame(maxWidth: .infinity).frame(height: 128)
                .background { Art(theme: theme, dark: p.dark) }
            VStack(spacing: 0) {
                Text(entered.step == .connected ? t("Connected") : t("Connect an AI")).font(.system(size: 21, weight: .bold))
                Text(entered.step == .connected ? t("Its opinions appear next to each item.") : t("In one sentence, it says what each item was for."))
                    .foregroundStyle(p.ink2.ui).multilineTextAlignment(.center).padding(.top, 4)
                if entered.step == .connected {
                    Text(verbatim: entered.model).font(.system(size: 12, weight: .medium)).padding(.horizontal, 12).padding(.vertical, 6)
                        .background(p.ink.ui.opacity(0.06), in: .capsule).padding(.top, 14)
                } else {
                    form.padding(.top, 20)
                }
                buttons.padding(.top, 20)
            }
            .padding(.horizontal, 24).padding(.top, 20).padding(.bottom, 22)
        }
        .font(.system(size: 13)).foregroundStyle(p.ink.ui)
        .frame(width: 460)
        .background(p.card.ui)
        .animation(.snappy(duration: 0.25), value: entered.step)
        .animation(.snappy(duration: 0.25), value: entered.service)
        .interactiveDismissDisabled(entered.isBusy)
        .task(id: [entered.service.name, entered.key]) { await entered.lookAhead() }
        .onAppear { isTyping = true }
    }

    private var form: some View {
        VStack(spacing: 14) {
            HStack(spacing: 8) { ForEach(Connecting.Service.allCases, id: \.self) { s in ServiceButton(service: s, on: entered.service == s) { entered.service = s } } }
            VStack(spacing: 0) {
                if entered.service == .other {
                    row(t("Address")) { typed($entered.address, t("Address"), "https://…/v1") }
                    p.line.ui.frame(height: 1)
                }
                row(t("API key")) {
                    if entered.service == .ollama {
                        Text(t("Not needed. It runs on this Mac.")).foregroundStyle(p.ink2.ui)
                    } else {
                        SecureField("", text: $entered.key, prompt: Text(entered.keepsKey ? t("Leave empty to keep the saved key") : entered.service == .other ? t("Leave empty if it needs none") : t("Paste it here")))
                            .focused($isTyping).accessibilityLabel(t("API key"))
                        if entered.key.isEmpty, let keys = entered.service.keys {
                            Button { NSWorkspace.shared.open(keys) } label: { HStack(spacing: 3) { Text(t("Get a key")); Image(systemName: "arrow.up.right").font(.system(size: 9.5, weight: .bold)) } }
                                .buttonStyle(.plain).fontWeight(.medium).foregroundStyle(p.accent.ui).fixedSize()
                        }
                    }
                }
                p.line.ui.frame(height: 1)
                row(t("Model")) { models }
            }
            .textFieldStyle(.plain).disabled(entered.isBusy).onSubmit(go)
            .background(p.ink.ui.opacity(p.dark ? 0.05 : 0.03)).clipShape(.rect(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(p.line.ui))
            if let problem = entered.problem {
                Text(problem).font(.system(size: 12)).foregroundStyle(p.warn.ui).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 12).padding(.vertical, 9).background(p.warn.ui.opacity(0.09), in: .rect(cornerRadius: 10))
            }
            Label(entered.service == .ollama ? t("Only models with “cloud” in their name send anything away.") : t("The key stays in your keychain. File contents are never sent."), systemImage: "lock.fill")
                .labelStyle(Small()).font(.system(size: 12)).foregroundStyle(p.ink2.ui)
        }
    }

    @ViewBuilder private var models: some View {
        if entered.step == .looking {
            Text(t("Looking for models…")).foregroundStyle(p.ink2.ui)
            Spacer()
            ProgressView().controlSize(.small)
        } else if let models = entered.models {
            if models.isEmpty {
                typed($entered.model, t("Model"), t("No list here. Type its name"))
            } else {
                Menu {
                    Picker(t("Model"), selection: $entered.model) { ForEach(models, id: \.self) { Text(verbatim: $0).tag($0) } }.pickerStyle(.inline).labelsHidden()
                } label: {
                    HStack { Text(verbatim: entered.model).fontWeight(.medium).lineLimit(1); Spacer(); Image(systemName: "chevron.up.chevron.down").font(.system(size: 10, weight: .semibold)).foregroundStyle(p.ink2.ui) }
                        .contentShape(.rect)
                }
                .menuStyle(.button).buttonStyle(.plain).accessibilityLabel(t("Model")).accessibilityValue(entered.model)
            }
        } else {
            Text(entered.service == .ollama || entered.service == .other ? "–" : t("Shown once the key is in")).foregroundStyle(p.ink3.ui)
        }
    }

    private var buttons: some View {
        HStack(spacing: 10) {
            if entered.step == .connected {
                Button(action: close) { Text(t("Done")).frame(width: 150) }.buttonStyle(Pill(role: .main, big: true)).keyboardShortcut(.defaultAction)
            } else {
                Button { entered.stop(); close() } label: { Text(t("Cancel")).frame(maxWidth: .infinity) }.buttonStyle(Pill(big: true)).keyboardShortcut(.cancelAction)
                Button(action: go) {
                    Text(entered.step == .trying ? t("Trying it out…") : entered.models == nil && entered.service == .other ? t("Find models") : t("Connect")).frame(maxWidth: .infinity)
                }
                .buttonStyle(Pill(role: .main, big: true)).keyboardShortcut(.defaultAction).disabled(!entered.isReady)
            }
        }
    }

    private func go() { Task { if entered.models == nil { await entered.look() } else { await entered.connect() } } }

    /// With a hint of its own: a plain field shows its prompt as dark as real text.
    private func typed(_ text: Binding<String>, _ name: String, _ hint: String) -> some View {
        TextField("", text: text).accessibilityLabel(name)
            .background(alignment: .leading) { if text.wrappedValue.isEmpty { Text(verbatim: hint).foregroundStyle(p.ink3.ui).allowsHitTesting(false).accessibilityHidden(true) } }
    }

    private func row(_ title: String, @ViewBuilder _ value: () -> some View) -> some View {
        HStack(spacing: 10) {
            Text(title).fontWeight(.semibold).frame(width: 62, alignment: .leading)
            value()
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 14).frame(height: 44)
    }
}

private struct Small: LabelStyle {
    func makeBody(configuration c: Configuration) -> some View { HStack(spacing: 5) { c.icon.font(.system(size: 10)); c.title } }
}

/// A square with a sign for a service. Not its logo, which is not ours to use.
private struct ServiceTile: View {
    @Environment(\.palette) private var p
    var service: Connecting.Service
    var side: CGFloat

    var body: some View {
        let color = service.color ?? p.kinds[0]
        Image(systemName: service.symbol).font(.system(size: side * 0.46, weight: .semibold)).foregroundStyle(.white)
            .frame(width: side, height: side)
            .background(LinearGradient(colors: [color.mix(.white, 0.2).ui, color.ui], startPoint: .top, endPoint: .bottom), in: .rect(cornerRadius: side * 0.26, style: .continuous))
            .accessibilityHidden(true)
    }
}

private struct ServiceButton: View {
    @Environment(\.palette) private var p
    var service: Connecting.Service
    var on: Bool
    var choose: () -> Void
    @State private var over = false

    var body: some View {
        Button(action: choose) {
            VStack(spacing: 8) {
                ServiceTile(service: service, side: 32)
                Text(service.name).font(.system(size: 12.5, weight: on ? .semibold : .medium))
            }
            .frame(maxWidth: .infinity).frame(height: 82)
            .background(on ? p.accent.ui.opacity(p.dark ? 0.16 : 0.08) : p.ink.ui.opacity(over ? 0.05 : p.dark ? 0.03 : 0), in: .rect(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(on ? p.accent.ui : p.line2.ui, lineWidth: on ? 2 : 1))
            .contentShape(.rect)
        }
        .buttonStyle(.plain).onHover { over = $0 }
        .accessibilityLabel(service.name).accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// This app and the AI, and what is between them: dots that move while it is tried out, then a tick.
private struct Link: View {
    @Environment(\.palette) private var p
    @Environment(\.accessibilityReduceMotion) private var still
    var service: Connecting.Service
    var step: Connecting.Step

    var body: some View {
        HStack(spacing: 14) {
            Image(nsImage: resource("AppIcon.icns").flatMap { NSImage(contentsOf: $0) } ?? NSApp.applicationIconImage).resizable().frame(width: 80, height: 80).padding(-8)
            if step == .connected {
                Image(systemName: "checkmark").font(.system(size: 13, weight: .bold)).foregroundStyle(p.onAccent.ui)
                    .frame(width: 30, height: 30).background(p.accent.ui, in: .circle).frame(width: 52).transition(.scale.combined(with: .opacity))
            } else {
                TimelineView(.animation(minimumInterval: 0.12, paused: still || step == .entering)) { time in
                    let lit = step == .entering || still ? -1 : Int(time.date.timeIntervalSinceReferenceDate / 0.16) % 5
                    HStack(spacing: 7) { ForEach(0..<5, id: \.self) { i in Circle().fill(p.ink.ui.opacity(i == lit ? 0.9 : 0.28)).frame(width: 5, height: 5) } }
                }
                .frame(width: 52)
            }
            ServiceTile(service: service, side: 64).shadow(color: .black.opacity(0.18), radius: 6, y: 3).id(service).transition(.scale(scale: 0.8).combined(with: .opacity))
        }
        .accessibilityHidden(true)
    }
}
