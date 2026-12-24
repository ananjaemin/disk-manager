import AppKit
import Kit
import SwiftUI

/// Everything known about one item: facts first, then what a delete takes.
struct DetailView: View {
    @Environment(\.palette) private var p
    var device: Device
    var item: Item
    var close: () -> Void

    var body: some View {
        let group = ItemGroup(id: item.group, items: [item])
        VStack(alignment: .leading, spacing: 0) {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    HStack(alignment: .top) {
                        KindTile(group: group, side: 42)
                        Spacer()
                        Button(action: close) { Image(systemName: "xmark").font(.system(size: 11, weight: .semibold)).frame(width: 28, height: 26).contentShape(.rect) }
                            .buttonStyle(.plain).foregroundStyle(p.ink2.ui).accessibilityLabel(t("Close"))
                    }
                    Text(item.title).font(.system(size: 17, weight: .bold)).padding(.top, 12).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                    Text(verdict).font(.system(size: 12.5, weight: .semibold)).foregroundStyle(tone).padding(.top, 3)
                    if let opinion = device.opinions[item.id] { say(opinion).padding(.top, 14) }
                    Divider().padding(.top, 14)
                    ForEach(facts, id: \.0) { label, value in fact(label, value) }
                    if !item.loses.isEmpty { list(t("Gone for good"), item.losses) }
                    if !item.history.isEmpty { list(t("History"), item.history.map(line)) }
                }
                .padding(16)
            }
            HStack(spacing: 8) {
                if device.host == nil, let path = item.path {
                    Button(t("Show in Finder")) { NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)]) }.buttonStyle(Pill())
                }
                Spacer(minLength: 0)
                if item.verdict != .blocked { Button(t("Delete…")) { device.ask([item]) }.buttonStyle(Pill()).disabled(device.isBusy) }
            }
            .padding(.horizontal, 16).padding(.vertical, 12)
        }
        .background(p.card.ui, in: .rect(cornerRadius: 14))
        .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(p.line.ui))
        .accessibilityElement(children: .contain).accessibilityLabel(t("Details"))
    }

    private var verdict: String {
        switch item.verdict {
        case .ready: t("Safe to delete")
        case .check: t("Needs a look")
        case .blocked: t("In use")
        }
    }

    private func line(_ h: HistoryEntry) -> String {
        let state = h.live == true ? " (\(t("running")))" : h.open == true ? " (\(t("open")))" : ""
        return "\(h.at.map { ago($0) } ?? "–")  \(h.source): \(h.title)\(state)"
    }

    private var tone: Color { item.verdict == .ready ? p.accent.ui : item.verdict == .check ? p.warn.ui : p.ink2.ui }

    private var facts: [(String, String)] {
        var all = [(t("What"), item.what.shown)]
        if !item.reasons.isEmpty { all.append((t("Look at"), item.reasons.map(\.shown).joined(separator: "\n"))) }
        if let last = item.lastActivity { all.append((t("Last activity"), "\(ago(last.at)) (\(t(last.source)))")) }
        all.append((t("To get it back"), item.recovery.shown))
        var space = t("At least {}", [size(item.size.sure)])
        let shared = item.size.max - item.size.sure
        if shared > max(50_000_000, item.size.max / 20) { space += ". " + t("{} more is shared with other folders", [size(shared)]) }
        if let at = item.facts.sizeAsOf { space += " (" + t("measured {}", [ago(at)]) + ")" }
        all.append((t("Space freed"), space))
        if let path = item.path { all.append((t("Where"), (path as NSString).abbreviatingWithTildeInPath)) }
        return all
    }

    private func say(_ o: Opinion) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(t("AI opinion, not a checked fact")).font(.system(size: 11.5)).foregroundStyle(p.ink3.ui)
            Text(o.title).fontWeight(.semibold)
            Text(o.what).foregroundStyle(p.ink2.ui)
            Text(o.why)
        }
        .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
        .frame(maxWidth: .infinity, alignment: .leading).padding(11)
        .background(p.accent.ui.opacity(p.dark ? 0.12 : 0.07), in: .rect(cornerRadius: 10))
    }

    private func fact(_ label: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(label).font(.system(size: 11.5)).foregroundStyle(p.ink3.ui)
            Text(value).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
        }
        .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
        .overlay(alignment: .bottom) { Hairline(inset: 0) }
    }

    private func list(_ label: String, _ lines: [String]) -> some View {
        fact(label, lines.prefix(8).joined(separator: "\n") + (lines.count > 8 ? "\n" + t("and {} more", [String(lines.count - 8)]) : ""))
    }
}

/// The last question. It lists exactly what goes and what each part costs.
struct ConfirmSheet: View {
    @Environment(\.palette) private var p
    var device: Device
    var asked: Device.Asking

    var body: some View {
        let bytes = asked.items.reduce(0) { $0 + $1.size.sure }
        VStack(alignment: .leading, spacing: 0) {
            Text(asked.items.count == 1 ? t("Delete “{}”?", [asked.items[0].title]) : t("Delete {} items from {}?", [String(asked.items.count), device.name]))
                .font(.system(size: 21, weight: .bold)).fixedSize(horizontal: false, vertical: true)
            Text(t("Frees at least {}. It does not go to the Trash.", [size(bytes)])).foregroundStyle(p.ink2.ui).padding(.top, 5)
            VStack(spacing: 0) {
                ForEach(ItemGroup.of(asked.items)) { g in
                    Hairline(inset: 0)
                    HStack(spacing: 12) {
                        KindTile(group: g)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(asked.items.count == 1 ? g.items[0].what.shown : "\(g.title) \(g.items.count)").fontWeight(.semibold).lineLimit(2)
                            Text(Set(g.items.map(\.recovery)).count == 1 ? g.items[0].recovery.shown : g.note).font(.system(size: 12)).foregroundStyle(p.ink2.ui).fixedSize(horizontal: false, vertical: true)
                        }
                        Spacer(minLength: 8)
                        Text(size(g.bytes)).fontWeight(.semibold).monospacedDigit()
                    }
                    .padding(.vertical, 10)
                }
            }
            .padding(.top, 16)
            if asked.items.count == 1, !asked.items[0].loses.isEmpty {
                VStack(alignment: .leading, spacing: 3) {
                    Text(asked.discard ? t("Unsaved work, backed up first") : t("Gone for good")).font(.system(size: 12, weight: .semibold)).foregroundStyle(p.warn.ui)
                    Text(asked.items[0].losses.prefix(8).joined(separator: "\n") + (asked.items[0].loses.count > 8 ? "\n" + t("and {} more", [String(asked.items[0].loses.count - 8)]) : ""))
                        .font(.system(size: 12)).textSelection(.enabled)
                }
                .frame(maxWidth: .infinity, alignment: .leading).padding(12).background(p.warn.ui.opacity(0.09), in: .rect(cornerRadius: 10)).padding(.bottom, 8)
            }
            Text(t("Each item is checked again right before. One that is in use or has changed is left alone.")).font(.system(size: 12)).foregroundStyle(p.ink2.ui).fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 10) {
                Button { device.asking = nil } label: { Text(t("Cancel")).frame(maxWidth: .infinity) }.buttonStyle(Pill(big: true)).keyboardShortcut(.cancelAction)
                Button { device.delete(asked) } label: { Text(t("Delete {}", [size(bytes)])).frame(maxWidth: .infinity) }.buttonStyle(Pill(role: .delete, big: true))
            }
            .padding(.top, 16)
        }
        .font(.system(size: 13)).foregroundStyle(p.ink.ui)
        .padding(.horizontal, 22).padding(.top, 24).padding(.bottom, 20)
        .frame(width: 440)
        .background(p.card.ui)
    }
}
