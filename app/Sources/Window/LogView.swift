import Kit
import SwiftUI

/// What was deleted, when, and how to get it back.
struct LogView: View {
    @Environment(\.palette) private var p
    var devices: [Device]
    @State var entries: [(device: Device, entry: LogEntry)]?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Text(t("Deleted items")).font(.system(size: 26, weight: .bold))
                Text(t("What was deleted, and how to get it back.")).foregroundStyle(p.ink2.ui).padding(.top, 5)
                if let entries {
                    if entries.isEmpty {
                        VStack(spacing: 6) {
                            Image(systemName: "clock").font(.system(size: 34, weight: .light)).foregroundStyle(p.ink3.ui)
                            Text(t("Nothing deleted yet")).font(.system(size: 15, weight: .semibold))
                        }
                        .frame(maxWidth: .infinity).padding(.top, 140)
                    }
                    ForEach(days(entries), id: \.0) { day, own in
                        Heading(title: day, value: size(own.reduce(0) { $0 + max(0, $1.entry.freed ?? 0) }))
                        Card { ForEach(Array(own.enumerated()), id: \.offset) { i, e in if i > 0 { Hairline() }; row(e.device, e.entry) } }
                    }
                } else { ProgressView().controlSize(.small).frame(maxWidth: .infinity).padding(.top, 140) }
            }
            .padding(22)
        }
        .task { if entries == nil { await load() } }
    }

    private func load() async {
        var all: [(device: Device, entry: LogEntry)] = []
        // Other Macs only when they answered this window already: a sleeping one would hold up the page.
        for d in devices where d.host == nil || d.checked != nil {
            all += ((try? await Engine().log(host: d.host)) ?? []).map { (d, $0) }
        }
        entries = all.sorted { $0.entry.at > $1.entry.at }
    }

    private func days(_ all: [(device: Device, entry: LogEntry)]) -> [(String, [(device: Device, entry: LogEntry)])] {
        var out: [(String, [(device: Device, entry: LogEntry)])] = []
        for e in all {
            let day = date(e.entry.at)?.formatted(date: .long, time: .omitted) ?? e.entry.at
            if out.last?.0 == day { out[out.count - 1].1.append(e) } else { out.append((day, [e])) }
        }
        return out
    }

    private func row(_ device: Device, _ e: LogEntry) -> some View {
        HStack(spacing: 11) {
            KindTile(group: ItemGroup(id: e.item.group.isEmpty ? e.item.kind : e.item.group, items: [e.item]))
            VStack(alignment: .leading, spacing: 1) {
                Text(e.item.title).fontWeight(.semibold).lineLimit(1)
                Text(note(e)).font(.system(size: 12)).foregroundStyle(e.event == "deleted" ? p.ink2.ui : p.warn.ui).fixedSize(horizontal: false, vertical: true)
                if let backup = e.backup, device.host != nil {
                    Text(t("Backup on that Mac: {}", [backup])).font(.system(size: 12)).foregroundStyle(p.ink2.ui).textSelection(.enabled)
                } else if let backup = e.backup {
                    Button(t("Show the backup")) { NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: backup)]) }
                        .buttonStyle(.plain).font(.system(size: 12, weight: .semibold)).foregroundStyle(p.accent.ui)
                }
            }
            Spacer(minLength: 8)
            VStack(alignment: .trailing, spacing: 1) {
                Text(size(max(0, e.freed ?? 0))).fontWeight(.semibold).monospacedDigit()
                Text(devices.count > 1 ? device.name : date(e.at)?.formatted(date: .omitted, time: .shortened) ?? "").font(.system(size: 12)).foregroundStyle(p.ink2.ui)
            }
        }
        .padding(.horizontal, 14).padding(.vertical, 9)
    }

    private func note(_ e: LogEntry) -> String {
        switch e.event {
        case "deleted": e.item.recovery.shown
        case "unfinished": t("Stopped halfway. Check what is left of it")
        default: t("Not deleted: {}", [e.error ?? ""])
        }
    }
}
