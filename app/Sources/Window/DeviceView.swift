import Kit
import SwiftUI

struct DeviceView: View {
    @Environment(\.palette) private var p
    @Bindable var device: Device
    var openLog: () -> Void

    var body: some View {
        GeometryReader { space in
            let wide = space.size.width > 700
            ZStack(alignment: .trailing) {
                if device.plan == nil {
                    Waiting(device: device)
                } else {
                    ScrollView { page.padding(.horizontal, 22).padding(.top, 18).padding(.bottom, 22) }
                        .padding(.trailing, wide && device.shownItem != nil ? 284 : 0)
                }
                if let item = device.shownItem {
                    DetailView(device: device, item: item, close: { device.detail = nil })
                        .frame(width: 276)
                        .shadow(color: .black.opacity(wide ? 0 : 0.2), radius: 18, y: 6)
                        .padding(8)
                        .transition(.move(edge: .trailing).combined(with: .opacity))
                }
            }
            .animation(.snappy(duration: 0.25), value: device.detail)
        }
        .sheet(item: $device.asking) { asked in ConfirmSheet(device: device, asked: asked).environment(\.palette, p) }
        .onExitCommand { device.detail = nil }
    }

    private var page: some View {
        VStack(alignment: .leading, spacing: 0) {
            top
            Hero(device: device, openLog: openLog).padding(.top, 12).padding(.bottom, 16)
            if !device.ready.isEmpty { MosaicView(device: device) }
            if let done = device.done { Skipped(outcomes: done.outcomes.filter { $0.status != "deleted" }) }
            if !device.ready.isEmpty {
                Heading(title: t("Safe to delete"), value: size(device.ready.reduce(0) { $0 + $1.bytes }))
                Card {
                    ForEach(device.ready) { g in
                        if g.id != device.ready.first?.id { Hairline(inset: 82) }
                        GroupRow(device: device, group: g, ticks: true)
                    }
                }
            }
            if !device.look.isEmpty {
                Heading(title: t("Needs a look"), value: size(device.look.reduce(0) { $0 + $1.bytes }))
                Card {
                    ForEach(device.look) { g in
                        if g.id != device.look.first?.id { Hairline() }
                        GroupRow(device: device, group: g, ticks: false)
                    }
                }
            }
            footer
        }
    }

    private var top: some View {
        HStack(spacing: 6) {
            Text(device.name).font(.system(size: 15, weight: .semibold))
            Spacer()
            if device.work == .scanning {
                ProgressView().controlSize(.small)
                Text(t("Checking…")).font(.system(size: 12)).foregroundStyle(p.ink2.ui)
            } else if device.isThinking {
                ProgressView().controlSize(.small)
                Text(t("The AI is looking")).font(.system(size: 12)).foregroundStyle(p.ink2.ui)
            } else if let plan = device.plan {
                Text(t("Checked {}", [ago(plan.createdAt)])).font(.system(size: 12)).foregroundStyle(p.ink2.ui)
            }
            Button { device.scan() } label: { Image(systemName: "arrow.clockwise").frame(width: 28, height: 26).contentShape(.rect) }
                .buttonStyle(.plain).foregroundStyle(p.ink2.ui).disabled(device.isBusy)
                .help(t("Check again")).accessibilityLabel(t("Check again"))
        }
        .frame(height: 26)
    }

    private var footer: some View {
        VStack(alignment: .leading, spacing: 8) {
            let used = device.items(.blocked)
            if !used.isEmpty {
                Label(t("{} items are in use and left alone: {}", [String(used.count), used.prefix(3).map(\.title).joined(separator: ", ")]), systemImage: "lock")
            }
            if let problem = device.problem { Label(problem, systemImage: "exclamationmark.triangle").foregroundStyle(p.warn.ui) }
            if let problem = device.aiProblem { Label(t("No AI opinions: {}", [problem]), systemImage: "exclamationmark.triangle") }
            if let warnings = device.plan?.warnings, !warnings.isEmpty {
                Label(t("Not everything could be checked: {}", [warnings.prefix(3).joined(separator: "; ")]), systemImage: "exclamationmark.triangle").foregroundStyle(p.warn.ui)
            }
        }
        .font(.system(size: 12)).foregroundStyle(p.ink2.ui).padding(.top, 18).padding(.horizontal, 2)
        .textSelection(.enabled)
    }
}

/// The one number: what can be freed now, or what just was.
private struct Hero: View {
    @Environment(\.palette) private var p
    var device: Device
    var openLog: () -> Void

    var body: some View {
        let picked = device.picked, bytes = picked.reduce(0) { $0 + $1.size.sure }
        let freed = device.done.map { max(0, $0.after - $0.before) }
        let all = device.ready.reduce(0) { $0 + $1.bytes }
        let shown = freed ?? (picked.isEmpty ? all : bytes)
        HStack(alignment: .bottom, spacing: 16) {
            VStack(alignment: .leading, spacing: 5) {
                HStack(alignment: .firstTextBaseline, spacing: 4) {
                    Text(gigabytes(shown)).font(.system(size: 58, weight: .bold)).tracking(-2.6).contentTransition(.numericText(value: Double(shown)))
                    Text("GB").font(.system(size: 26, weight: .semibold))
                    Text(freed != nil ? t("freed") : t("can be freed")).font(.system(size: 15, weight: .semibold)).foregroundStyle(freed != nil ? p.accent.ui : p.ink2.ui).padding(.leading, 4)
                }
                .monospacedDigit()
                .foregroundStyle(freed != nil ? p.accent.ui : picked.isEmpty ? p.ink3.ui : p.ink.ui)
                .animation(.snappy, value: shown)
                .accessibilityElement(children: .combine)
                caption(picked, bytes, freed)
            }
            Spacer(minLength: 0)
            Button(t("Delete…")) { device.ask(picked) }
                .buttonStyle(Pill(role: .main, big: true)).disabled(picked.isEmpty || device.isBusy)
                .keyboardShortcut(.delete, modifiers: .command)
        }
    }

    @ViewBuilder private func caption(_ picked: [Item], _ bytes: Int64, _ freed: Int64?) -> some View {
        let free = device.free ?? 0
        HStack(spacing: 8) {
            if case let .cleaning(name) = device.work {
                ProgressView().controlSize(.small)
                Text(name.isEmpty ? t("Deleting…") : t("Deleting {}", [name])).lineLimit(1)
            } else if freed != nil {
                Text(t("{} free now", [size(free)]))
                Button(t("Show the log"), action: openLog).buttonStyle(.plain).foregroundStyle(p.accent.ui).fontWeight(.semibold)
            } else if picked.isEmpty {
                Text(device.ready.isEmpty ? t("{} free. Nothing to clean up", [size(free)]) : t("{} free. Choose what to delete", [size(free)]))
            } else {
                Text(t("{} → {} free · {} chosen, at least", [size(free), size(free + bytes), String(picked.count)]))
            }
        }
        .monospacedDigit().foregroundStyle(p.ink2.ui)
    }
}

/// The space that can come back, true to size. Full color goes, pale stays.
private struct MosaicView: View {
    @Environment(\.palette) private var p
    var device: Device

    var body: some View {
        let groups = device.ready
        let total = Double(groups.reduce(0) { $0 + $1.bytes }) / 1e9
        GeometryReader { space in
            let parts = groups.map { (value: $0, weight: Double(max($0.bytes, 1))) }
            ZStack(alignment: .topLeading) {
                ForEach(mosaic(parts, in: CGRect(origin: .zero, size: space.size)), id: \.value.id) { g, frame in
                    tile(g, frame.insetBy(dx: 2.5, dy: 2.5)).position(x: frame.midX, y: frame.midY)
                        .transition(.scale(scale: 0.7).combined(with: .opacity))
                }
            }
            .animation(.snappy(duration: 0.45), value: groups.map(\.id))
        }
        .frame(height: min(172, max(74, 33 * total.squareRoot())))
        .padding(.horizontal, -2.5)
        // The list below says the same with real check boxes.
        .accessibilityHidden(true)
    }

    private func tile(_ g: ItemGroup, _ f: CGRect) -> some View {
        let on = g.items.filter { device.chosen.contains($0.id) }.count * 2 >= g.items.count
        let big = f.width > 108 && f.height > 58, middle = f.width > 44 && f.height > 24
        let color = p.kinds[g.color]
        return Button { device.pick(g.items, !g.items.allSatisfy { device.chosen.contains($0.id) }) } label: {
            ZStack(alignment: .bottomLeading) {
                Canvas { c, size in
                    let cells = mosaic(g.items.sorted { $0.size.sure > $1.size.sure }.prefix(60).map { (value: $0.id, weight: Double(max($0.size.sure, 1))) }, in: CGRect(origin: .zero, size: size))
                    for (id, r) in cells {
                        let goes = device.chosen.contains(id)
                        c.fill(Path(r), with: .color(goes ? color.ui : p.pale(g.color).ui))
                        if big { c.stroke(Path(r), with: .color(goes ? .white.opacity(0.16) : color.ui.opacity(0.2)), lineWidth: 1) }
                    }
                    if on { c.fill(Path(CGRect(origin: .zero, size: size)), with: .linearGradient(Gradient(colors: [.white.opacity(0.13), .clear, .black.opacity(0.1)]), startPoint: .zero, endPoint: CGPoint(x: size.width * 0.3, y: size.height))) }
                }
                if big {
                    VStack(alignment: .leading, spacing: 1) {
                        if f.height > 84 { Image(systemName: g.symbol).font(.system(size: 16, weight: .medium)); Spacer(minLength: 0) }
                        Text(size(g.bytes)).font(.system(size: 17, weight: .bold)).monospacedDigit()
                        Text(g.title).font(.system(size: 12, weight: .medium)).lineLimit(1)
                    }
                    .padding(.horizontal, 12).padding(.vertical, 10)
                } else if middle {
                    Text(gigabytes(g.bytes)).font(.system(size: 12, weight: .bold)).monospacedDigit().frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
            .foregroundStyle(on ? .white : p.onPale(g.color).ui)
            .frame(width: max(1, f.width), height: max(1, f.height), alignment: .leading)
            .clipShape(.rect(cornerRadius: min(13, min(f.width, f.height) / 3)))
            .overlay(RoundedRectangle(cornerRadius: min(13, min(f.width, f.height) / 3)).strokeBorder(on ? .white.opacity(0.1) : color.ui.opacity(0.38)))
        }
        .buttonStyle(.plain).help("\(g.title) \(size(g.bytes))")
    }
}

private struct GroupRow: View {
    @Environment(\.palette) private var p
    var device: Device
    var group: ItemGroup
    /// Items that need a look have no box: each is decided on its own.
    var ticks: Bool

    var body: some View {
        let key = (ticks ? "" : "look-") + group.id
        let open = device.opened.contains(key), one = group.items.count == 1 ? group.items[0] : nil
        let on = group.items.filter { device.chosen.contains($0.id) }.count
        VStack(spacing: 0) {
            row(selected: one != nil && device.detail == one?.id) {
                if ticks { Tick(state: on == 0 ? false : on == group.items.count ? true : nil, label: group.title) { device.pick(group.items, on < group.items.count) } }
                Button { if let one { device.detail = device.detail == one.id ? nil : one.id } else { withAnimation(.snappy(duration: 0.2)) { device.opened.formSymmetricDifference([key]) } } } label: {
                    HStack(spacing: 11) {
                        KindTile(group: group)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(one.map(\.title) ?? group.title).fontWeight(.semibold).lineLimit(1)
                            Text(ticks ? (one == nil ? group.note : one!.what.shown) : one?.reasons.first?.shown ?? t("{} items", [String(group.items.count)]))
                                .font(.system(size: 12)).foregroundStyle(p.ink2.ui).lineLimit(1)
                        }
                        Spacer(minLength: 8)
                        if let one, let opinion = device.opinions[one.id], tells(opinion) { AdviceTag(opinion: opinion) }
                        Text(size(group.bytes)).fontWeight(.semibold).monospacedDigit()
                        Image(systemName: one == nil ? "chevron.right" : "info.circle").font(.system(size: one == nil ? 10 : 14, weight: one == nil ? .bold : .regular))
                            .rotationEffect(.degrees(open && one == nil ? 90 : 0)).foregroundStyle(p.ink3.ui).frame(width: 20)
                    }
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityHint(one == nil ? (open ? t("Hides its items") : t("Shows its items")) : t("Shows details"))
            }
            .frame(minHeight: 52)
            if open, one == nil {
                ForEach(group.items) { i in
                    row(selected: device.detail == i.id) {
                        if ticks { Tick(state: device.chosen.contains(i.id), label: i.name) { device.pick([i], !device.chosen.contains(i.id)) } }
                        Button { device.detail = device.detail == i.id ? nil : i.id } label: {
                            let opinion = device.opinions[i.id]
                            HStack(spacing: 11) {
                                VStack(alignment: .leading, spacing: 1) {
                                    Text(i.title).lineLimit(1).truncationMode(.middle)
                                    if let opinion { Text(opinion.what).font(.system(size: 12)).foregroundStyle(p.ink2.ui).lineLimit(1) }
                                }
                                Spacer(minLength: 0)
                                if let opinion, tells(opinion) { AdviceTag(opinion: opinion) }
                                Text(size(i.size.sure)).monospacedDigit().foregroundStyle(p.ink2.ui).padding(.trailing, 31)
                            }
                            .frame(minHeight: opinion == nil ? 32 : 44).contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(.leading, 0)
                    .environment(\.indent, 41)
                }
                .padding(.bottom, 0)
            }
        }
    }

    /// Agreeing with “safe to delete” says nothing new.
    private func tells(_ o: Opinion) -> Bool { !ticks || o.advice != .delete }

    private func row(selected: Bool, @ViewBuilder _ content: () -> some View) -> some View {
        RowBody(selected: selected) { content() }
    }
}

extension EnvironmentValues { @Entry var indent: CGFloat = 0 }

private struct RowBody<Content: View>: View {
    @Environment(\.palette) private var p
    @Environment(\.indent) private var indent
    var selected: Bool
    @ViewBuilder var content: Content
    @State private var over = false

    var body: some View {
        HStack(spacing: 11) { content }
            .padding(.leading, 14 + indent).padding(.trailing, 12)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(selected ? p.accent.ui.opacity(p.dark ? 0.15 : 0.1) : over ? p.ink.ui.opacity(0.04) : .clear)
            .onHover { over = $0 }
    }
}

/// The AI's view in a word. Outlined, so it is not taken for the checked verdict.
struct AdviceTag: View {
    @Environment(\.palette) private var p
    var opinion: Opinion

    var body: some View {
        let color = opinion.advice == .delete ? p.accent.ui : opinion.advice == .keep ? p.warn.ui : p.ink2.ui
        Text("AI · " + opinion.title).font(.system(size: 11, weight: .medium)).foregroundStyle(color).lineLimit(1).fixedSize()
            .padding(.horizontal, 7).padding(.vertical, 2)
            .overlay(RoundedRectangle(cornerRadius: 7).strokeBorder(color.opacity(0.35)))
    }
}

/// Items that were left alone after all, and why.
private struct Skipped: View {
    @Environment(\.palette) private var p
    var outcomes: [Outcome]

    var body: some View {
        if !outcomes.isEmpty {
            Heading(title: t("Left alone"), value: String(outcomes.count))
            Card {
                ForEach(outcomes) { o in
                    if o.id != outcomes.first?.id { Hairline(inset: 14) }
                    VStack(alignment: .leading, spacing: 1) {
                        Text(o.name).fontWeight(.semibold)
                        Text(([o.detail] + o.reasons).map(\.shown).joined(separator: " · ")).font(.system(size: 12)).foregroundStyle(p.ink2.ui).fixedSize(horizontal: false, vertical: true)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 14).padding(.vertical, 9)
                }
            }
        }
    }
}

/// Before the first answer, and when a Mac cannot be reached.
private struct Waiting: View {
    @Environment(\.palette) private var p
    var device: Device

    var body: some View {
        VStack(spacing: 6) {
            Laptop(used: device.problem == nil ? 0 : nil, width: 92).padding(.bottom, 10)
            if let problem = device.problem {
                Text(device.host == nil ? t("This Mac could not be checked") : t("{} cannot be reached", [device.name])).font(.system(size: 18, weight: .bold))
                Text(problem).foregroundStyle(p.ink2.ui).textSelection(.enabled).multilineTextAlignment(.center)
                Button(t("Try again")) { device.scan() }.buttonStyle(Pill()).padding(.top, 12)
            } else {
                Text(t("Looking for what can go")).font(.system(size: 18, weight: .bold))
                Text(t("The first look reads every folder and takes several minutes. Later ones take seconds.")).foregroundStyle(p.ink2.ui).multilineTextAlignment(.center)
                ProgressView().controlSize(.small).padding(.top, 12)
            }
        }
        .padding(30).frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}
