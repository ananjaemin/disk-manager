import AppKit
import Kit
import SwiftUI

/// What a person enters to connect an AI. The engine tries it out and saves it, only when it works.
@MainActor @Observable
final class Connecting {
    enum Service: CaseIterable {
        case anthropic, openai, ollama, other

        var name: String { switch self { case .anthropic: "Anthropic"; case .openai: "OpenAI"; case .ollama: "Ollama"; case .other: t("Other") } }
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
        /// Good enough for one sentence, and not the dearest.
        var usual: String? { switch self { case .anthropic: "sonnet"; case .openai: "mini"; default: nil } }
    }

    var service: Service { didSet { if service != oldValue { key = ""; startOver() } } }
    var address: String { didSet { if address != oldValue { startOver() } } }
    var key = "" { didSet { if key != oldValue { startOver() } } }
    var model: String
    /// What the AI offers. Nil until it was asked, empty when it has no list.
    var models: [String]?
    var problem: String?
    private(set) var isBusy = false

    private let now: Files.AI?
    private let engine = Engine()

    init(now: Files.AI?) {
        self.now = now
        service = now.map { now in Service.allCases.first { $0.url == now.url } ?? .other } ?? .anthropic
        address = now?.url ?? ""
        model = now?.model ?? ""
    }

    var url: String { service == .other ? address.trimmingCharacters(in: .whitespaces) : service.url }
    var keepsKey: Bool { now.map { $0.hasKey && $0.url == url } ?? false }
    /// The next step has what it needs.
    var isReady: Bool {
        if isBusy || url.isEmpty { return false }
        return models == nil ? service == .ollama || service == .other || !key.isEmpty || keepsKey : !model.isEmpty
    }

    private func startOver() { (models, problem) = (nil, nil) }

    /// First the list of models, then the connection. True when the AI is connected.
    func next() async -> Bool {
        guard isReady else { return false }
        (isBusy, problem) = (true, nil)
        defer { isBusy = false }
        do {
            guard models == nil else {
                problem = try await engine.ai("connect", url: url, model: model, key: key).problem?.shown
                return problem == nil
            }
            let answer = try await engine.ai("models", url: url, key: key)
            problem = answer.problem?.shown
            if problem == nil, answer.models.isEmpty, service == .ollama { problem = t("Ollama has no models yet. Download one first.") }
            guard problem == nil else { return false }
            models = answer.models
            if !answer.models.isEmpty, !answer.models.contains(model) {
                model = service.usual.flatMap { usual in answer.models.first { $0.contains(usual) } } ?? answer.models[0]
            }
        } catch { problem = error.localizedDescription }
        return false
    }

    func stop() { engine.stop() }
}

struct ConnectSheet: View {
    @Environment(\.palette) private var p
    @Bindable var entered: Connecting
    /// Called at the end, with true when an AI was connected.
    var close: (Bool) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(t("Connect an AI")).font(.system(size: 21, weight: .bold))
            Text(t("It says in a sentence what each item was for. It changes no verdict and deletes nothing.")).foregroundStyle(p.ink2.ui)
                .fixedSize(horizontal: false, vertical: true).padding(.top, 5)
            VStack(alignment: .leading, spacing: 14) {
                Picker(t("AI"), selection: $entered.service) { ForEach(Connecting.Service.allCases, id: \.self) { Text($0.name).tag($0) } }
                    .pickerStyle(.segmented).labelsHidden()
                if entered.service == .other {
                    field(t("Address"), t("OpenAI's or Anthropic's format, such as http://localhost:1234/v1")) {
                        TextField("", text: $entered.address, prompt: Text(verbatim: "https://…/v1/chat/completions"))
                    }
                }
                if entered.service != .ollama {
                    field(t("API key"), t("Kept in the keychain of this Mac. The provider bills your own account."), link: entered.service.keys) {
                        SecureField("", text: $entered.key, prompt: Text(entered.keepsKey ? t("Leave empty to keep the saved key") : entered.service == .other ? t("Leave empty if it needs none") : t("Paste it here")))
                    }
                }
                if let models = entered.models {
                    if models.isEmpty {
                        field(t("Model"), t("This server has no list of models. Type the name.")) { TextField("", text: $entered.model) }
                    } else {
                        HStack {
                            Text(t("Model")).fontWeight(.semibold)
                            Spacer()
                            Picker(t("Model"), selection: $entered.model) { ForEach(models, id: \.self) { Text(verbatim: $0).tag($0) } }.labelsHidden().fixedSize()
                        }
                    }
                }
            }
            .textFieldStyle(.roundedBorder).disabled(entered.isBusy).onSubmit(go).padding(.top, 18)
            Text(entered.service == .ollama ? t("Runs on this Mac and needs no key. Only models with “cloud” in their name send anything away.")
                : t("It gets names, paths and titles, never what is in a file."))
                .font(.system(size: 12)).foregroundStyle(p.ink2.ui).fixedSize(horizontal: false, vertical: true).padding(.top, 14)
            if let problem = entered.problem {
                Label(problem, systemImage: "exclamationmark.triangle").font(.system(size: 12)).foregroundStyle(p.warn.ui).textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true).padding(.top, 10)
            }
            HStack(spacing: 10) {
                Button { entered.stop(); close(false) } label: { Text(t("Cancel")).frame(maxWidth: .infinity) }.buttonStyle(Pill(big: true)).keyboardShortcut(.cancelAction)
                Button(action: go) {
                    HStack(spacing: 7) {
                        if entered.isBusy { ProgressView().controlSize(.small) }
                        Text(entered.models == nil ? entered.isBusy ? t("Looking for models…") : t("Next") : entered.isBusy ? t("Trying it out…") : t("Try it out and connect"))
                    }
                    .frame(maxWidth: .infinity)
                }
                .buttonStyle(Pill(role: .main, big: true)).keyboardShortcut(.defaultAction).disabled(!entered.isReady)
            }
            .padding(.top, 18)
        }
        .font(.system(size: 13)).foregroundStyle(p.ink.ui)
        .padding(.horizontal, 22).padding(.top, 24).padding(.bottom, 20)
        .frame(width: 440)
        .background(p.card.ui)
        .interactiveDismissDisabled(entered.isBusy)
    }

    private func go() { Task { if await entered.next() { close(true) } } }

    private func field(_ title: String, _ note: String, link: URL? = nil, @ViewBuilder _ input: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack {
                Text(title).fontWeight(.semibold)
                Spacer()
                if let link { Button(t("Get a key")) { NSWorkspace.shared.open(link) }.buttonStyle(.plain).foregroundStyle(p.accent.ui) }
            }
            input().accessibilityLabel(title)
            Text(note).font(.system(size: 12)).foregroundStyle(p.ink2.ui).fixedSize(horizontal: false, vertical: true)
        }
    }
}
