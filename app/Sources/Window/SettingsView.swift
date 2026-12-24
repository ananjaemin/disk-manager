import Kit
import SwiftUI

struct SettingsView: View {
    @Environment(\.palette) private var p
    @Bindable var model: Model
    @State private var number = Settings.number
    @State private var daily = Settings.daily
    @State private var atLogin = Helper.atLogin
    @State private var opinions = Settings.opinions
    @State var ai = Files.ai()
    @State private var connecting: Connecting?
    @State private var aiProblem: String?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Text(t("Settings")).font(.system(size: 26, weight: .bold))
                Heading(title: t("Theme"))
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 118), spacing: 12)], spacing: 14) {
                    ForEach(Theme.order, id: \.self) { id in ThemeButton(id: id, on: model.theme == id) { model.theme = id } }
                }
                Heading(title: t("Appearance"))
                Picker(t("Appearance"), selection: $model.look) {
                    Text(t("Like the system")).tag(Settings.Look.system)
                    Text(t("Light")).tag(Settings.Look.light)
                    Text(t("Dark")).tag(Settings.Look.dark)
                }
                .pickerStyle(.segmented).labelsHidden().fixedSize()
                Heading(title: t("AI opinions"))
                Card {
                    if let ai {
                        line(t("Ask {}", [ai.model]), t("Sends names and titles, never what is in a file. It changes no verdict")) {
                            Toggle(t("AI opinions"), isOn: $opinions).toggleStyle(.switch).labelsHidden()
                        }
                        Hairline(inset: 14)
                        line(t("Connected"), ai.server) {
                            HStack(spacing: 8) {
                                Button(t("Change…")) { connecting = Connecting(now: ai) }
                                Button(t("Disconnect"), action: disconnect)
                            }
                            .buttonStyle(Pill())
                        }
                    } else {
                        line(t("No AI is connected"), t("One can say in a sentence what each item was for")) {
                            Button(t("Connect…")) { connecting = Connecting(now: nil) }.buttonStyle(Pill())
                        }
                    }
                }
                if let aiProblem { Label(aiProblem, systemImage: "exclamationmark.triangle").font(.system(size: 12)).foregroundStyle(p.warn.ui).padding(.top, 8) }
                Heading(title: t("Menu bar"))
                Card {
                    line(t("Free space next to the icon"), t("A number says more than an icon, but takes room")) {
                        Picker(t("Free space next to the icon"), selection: $number) {
                            Text(t("Always")).tag(Settings.Number.always)
                            Text(t("When low")).tag(Settings.Number.low)
                            Text(t("Never")).tag(Settings.Number.never)
                        }
                        .labelsHidden().fixedSize()
                    }
                    Hairline(inset: 14)
                    line(t("Open at login"), t("Uses about 15 MB of memory")) { Toggle(t("Open at login"), isOn: $atLogin).toggleStyle(.switch).labelsHidden() }
                    Hairline(inset: 14)
                    line(t("Check once a day"), t("When the Mac has time for it. It deletes nothing")) { Toggle(t("Check once a day"), isOn: $daily).toggleStyle(.switch).labelsHidden() }
                }
                HStack {
                    Text("Disk Manager \(Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "")")
                    Spacer()
                    if let file = resource("Licenses.txt") {
                        Button(t("Licenses")) { NSWorkspace.shared.open(file) }.buttonStyle(.plain).foregroundStyle(p.accent.ui)
                    }
                }
                .font(.system(size: 12)).foregroundStyle(p.ink2.ui).padding(.horizontal, 2).padding(.top, 20)
            }
            .padding(22)
        }
        .onChange(of: opinions) {
            Settings.opinions = opinions
            askAnew()
        }
        .sheet(isPresented: Binding { connecting != nil } set: { if !$0 { connecting = nil } }) {
            if let connecting { ConnectSheet(entered: connecting, theme: Theme.named(model.theme), close: closed).environment(\.palette, p) }
        }
        .onChange(of: number) { Settings.number = number }
        .onChange(of: daily) { Settings.daily = daily }
        .onChange(of: atLogin) { Helper.atLogin = atLogin; atLogin = Helper.atLogin }
    }

    private func closed() {
        let isNew = connecting?.step == .connected
        connecting = nil
        ai = Files.ai()
        guard isNew else { return }
        aiProblem = nil
        if opinions { askAnew() } else { opinions = true }
    }

    /// Asks the AI that is connected now, if any.
    private func askAnew() { model.devices.forEach { $0.forgetOpinions(); $0.advise() } }

    private func disconnect() {
        Task {
            do { aiProblem = try await Engine().disconnectAI().problem?.shown } catch { aiProblem = error.localizedDescription }
            ai = Files.ai()
            askAnew()
        }
    }

    private func line(_ title: String, _ note: String, @ViewBuilder _ control: () -> some View) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 1) {
                Text(title).fontWeight(.semibold)
                Text(note).font(.system(size: 12)).foregroundStyle(p.ink2.ui).fixedSize(horizontal: false, vertical: true)
            }
            Spacer()
            control()
        }
        .padding(.horizontal, 14).frame(minHeight: 54)
    }
}

private struct ThemeButton: View {
    @Environment(\.palette) private var p
    var id: String
    var on: Bool
    var choose: () -> Void

    var body: some View {
        let theme = Theme.named(id), own = theme.palette(dark: p.dark)
        Button(action: choose) {
            VStack(spacing: 7) {
                Art(theme: theme, dark: p.dark)
                    .overlay(alignment: .bottom) {
                        HStack(spacing: 3) { ForEach(0..<3) { i in RoundedRectangle(cornerRadius: 4).fill(own.kinds[i].ui).frame(maxWidth: [50, 30, 20][i]) } }
                            .frame(height: 30).padding(6).padding(.bottom, 14).background(own.card.ui, in: .rect(cornerRadius: 7)).offset(y: 12).padding(.horizontal, 14)
                    }
                    .frame(height: 70).clipShape(.rect(cornerRadius: 12))
                    .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(p.line2.ui))
                    .padding(3)
                    .overlay(RoundedRectangle(cornerRadius: 15).strokeBorder(on ? p.accent.ui : .clear, lineWidth: 2.5))
                Text(t(id).capitalized).fontWeight(on ? .bold : .medium)
            }
        }
        .buttonStyle(.plain).accessibilityLabel(t(id).capitalized).accessibilityAddTraits(on ? .isSelected : [])
    }
}
