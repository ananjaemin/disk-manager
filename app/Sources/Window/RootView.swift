import Kit
import SwiftUI

typealias Text = SwiftUI.Text

struct RootView: View {
    @Bindable var model: Model
    @Environment(\.colorScheme) private var system

    var body: some View {
        let dark = model.look == .system ? system == .dark : model.look == .dark
        let theme = Theme.named(model.theme)
        let p = theme.palette(dark: dark)
        HStack(spacing: 0) {
            Sidebar(model: model).frame(width: 186)
            page
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(p.pane.ui)
                .clipShape(.rect(cornerRadius: 14))
                .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(p.line2.ui, lineWidth: 0.5))
                .shadow(color: .black.opacity(0.07), radius: 2, y: 1)
                .padding([.vertical, .trailing], 8)
        }
        .background {
            Art(theme: theme, dark: dark).overlay((dark ? NSColor(hex: "#1f2225") : .white).mix(NSColor(hex: theme.tint), dark ? 0.14 : 0.04).ui.opacity(0.55))
        }
        .ignoresSafeArea()
        .environment(\.palette, p)
        .foregroundStyle(p.ink.ui)
        .font(.system(size: 13))
        .tint(p.accent.ui)
        .preferredColorScheme(model.look == .system ? nil : dark ? .dark : .light)
    }

    @ViewBuilder private var page: some View {
        switch model.page {
        case .device: if let device = model.current { DeviceView(device: device, openLog: { model.page = .log }).id(device.id) }
        case .log: LogView(devices: model.devices)
        case .settings: SettingsView(model: model)
        }
    }
}

private struct Sidebar: View {
    var model: Model

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(model.devices) { d in
                row(on: model.page == .device(d.id), action: { model.open(d) }) {
                    Laptop(used: used(d))
                    VStack(alignment: .leading, spacing: 1) {
                        Text(model.name(d)).fontWeight(.semibold).lineLimit(1)
                        Text(state(d)).font(.system(size: 12).monospacedDigit()).opacity(0.72).lineLimit(1)
                    }
                }
            }
            Spacer()
            row(on: model.page == .log, action: { model.page = .log }) { Image(systemName: "clock").frame(width: 30); Text(t("Deleted items")).fontWeight(.medium) }
            row(on: model.page == .settings, action: { model.page = .settings }) { Image(systemName: "gearshape").frame(width: 30); Text(t("Settings")).fontWeight(.medium) }
        }
        .padding(.horizontal, 10).padding(.top, 52).padding(.bottom, 12)
    }

    private func used(_ d: Device) -> Double? {
        guard let free = d.free, let total = d.total, total > 0 else { return nil }
        return 1 - Double(free) / Double(total)
    }

    private func state(_ d: Device) -> String {
        if d.host != nil, d.problem != nil { return t("Not connected") }
        guard let free = d.free else { return d.isBusy ? t("Checking…") : t("Not checked yet") }
        return t("{} free", [size(free)])
    }

    private func row(on: Bool, action: @escaping () -> Void, @ViewBuilder _ label: () -> some View) -> some View {
        Button(action: action) {
            HStack(spacing: 9) { label(); Spacer(minLength: 0) }
                .padding(.horizontal, 8).padding(.vertical, 7).frame(minHeight: 36)
                .background(Selection(on: on))
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

private struct Selection: View {
    @Environment(\.palette) private var p
    var on: Bool
    @State private var over = false
    var body: some View {
        RoundedRectangle(cornerRadius: 11)
            .fill(Color.white.opacity(on ? (p.dark ? 0.13 : 0.62) : over ? (p.dark ? 0.05 : 0.25) : 0))
            .onHover { over = $0 }
    }
}
