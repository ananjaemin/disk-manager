import CoreGraphics

/// Splits a rectangle by weight, always along its longer side, so areas are true to size.
public func mosaic<T>(_ parts: [(value: T, weight: Double)], in r: CGRect) -> [(value: T, frame: CGRect)] {
    guard parts.count > 1 else { return parts.map { ($0.value, r) } }
    let total = parts.reduce(0) { $0 + $1.weight }
    guard total > 0 else { return [] }
    var cut = 1, sum = parts[0].weight
    while cut < parts.count - 1, sum + parts[cut].weight / 2 < total / 2 { sum += parts[cut].weight; cut += 1 }
    let share = sum / total
    let (a, b) = r.width >= r.height
        ? r.divided(atDistance: r.width * share, from: .minXEdge)
        : r.divided(atDistance: r.height * share, from: .minYEdge)
    return mosaic(Array(parts[..<cut]), in: a) + mosaic(Array(parts[cut...]), in: b)
}
