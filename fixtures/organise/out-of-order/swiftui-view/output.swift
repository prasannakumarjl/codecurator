import SwiftUI

struct OrderRow: View {
    enum Style { case plain, bold }

    @Environment(\.dismiss) private var dismiss

    let title: String
    @Binding var isSelected: Bool

    @State private var count = 0

    init(title: String, isSelected: Binding<Bool>) {
        self.title = title
        self._isSelected = isSelected
    }

    var body: some View {
        HStack {
            header
            Text("\(count)")
        }
    }

    private var header: some View {
        Text(title)
    }

    // Tapping bumps the counter.
    func increment() {
        count += 1
    }
}
