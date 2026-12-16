// One spacing scale and a few radii for the whole app, matching the Mac
// app (src/ui/space.rs: 4 / 8 / 16), plus 24 between hour sections.

import UIKit

enum Space {
    static let xs: CGFloat = 4
    static let m: CGFloat = 8
    static let s: CGFloat = 12
    static let l: CGFloat = 16
    static let xl: CGFloat = 24
}

enum Radius {
    static let card: CGFloat = 12
    static let pill: CGFloat = 6
}

/// A card: title (wrapping) and the first line of its description.
struct CardContentConfiguration: UIContentConfiguration {
    var title: String
    var summary: String?
    var done: Bool
    /// Space around the card itself, for hosts (table cells) whose background
    /// is inset from the cell.
    var outer = NSDirectionalEdgeInsets.zero

    func makeContentView() -> UIView & UIContentView { CardContentView(self) }
    func updated(for state: UIConfigurationState) -> CardContentConfiguration { self }
}

final class CardContentView: UIView, UIContentView {
    private let titleLabel = UILabel()
    private let summaryLabel = UILabel()

    var configuration: UIContentConfiguration {
        didSet { apply() }
    }

    init(_ configuration: CardContentConfiguration) {
        self.configuration = configuration
        super.init(frame: .zero)
        titleLabel.numberOfLines = 0
        titleLabel.adjustsFontForContentSizeCategory = true
        summaryLabel.numberOfLines = 2
        summaryLabel.font = UIFontMetrics(forTextStyle: .subheadline)
            .scaledFont(for: .systemFont(ofSize: 14, weight: .regular))
        summaryLabel.adjustsFontForContentSizeCategory = true
        summaryLabel.textColor = .secondaryLabel

        let stack = UIStackView(arrangedSubviews: [titleLabel, summaryLabel])
        stack.axis = .vertical
        stack.spacing = Space.xs / 2
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        let outer = configuration.outer
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: topAnchor, constant: Space.s + outer.top),
            stack.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -(Space.s + outer.bottom)),
            stack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.s + outer.leading),
            stack.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -(Space.s + outer.trailing)),
        ])
        apply()
    }

    required init?(coder: NSCoder) { fatalError() }

    private func apply() {
        guard let c = configuration as? CardContentConfiguration else { return }
        let font = UIFontMetrics(forTextStyle: .body).scaledFont(for: .systemFont(ofSize: 16, weight: .medium))
        var attributes: [NSAttributedString.Key: Any] = [
            .font: font,
            .foregroundColor: c.done ? UIColor.secondaryLabel : UIColor.label,
        ]
        if c.done { attributes[.strikethroughStyle] = NSUnderlineStyle.single.rawValue }
        titleLabel.attributedText = NSAttributedString(string: c.title, attributes: attributes)
        summaryLabel.text = c.summary
        summaryLabel.isHidden = c.summary == nil
    }
}

/// The slot an empty hour shows: tap to add, or drop a card on it.
struct EmptySlotConfiguration: UIContentConfiguration {
    func makeContentView() -> UIView & UIContentView { EmptySlotView(self) }
    func updated(for state: UIConfigurationState) -> EmptySlotConfiguration { self }
}

final class EmptySlotView: UIView, UIContentView {
    var configuration: UIContentConfiguration

    init(_ configuration: EmptySlotConfiguration) {
        self.configuration = configuration
        super.init(frame: .zero)
        let label = UILabel()
        label.text = "Add a card"
        label.font = UIFontMetrics(forTextStyle: .subheadline).scaledFont(for: .systemFont(ofSize: 15))
        label.adjustsFontForContentSizeCategory = true
        label.textColor = .tertiaryLabel
        label.translatesAutoresizingMaskIntoConstraints = false
        addSubview(label)
        NSLayoutConstraint.activate([
            label.topAnchor.constraint(equalTo: topAnchor, constant: Space.s),
            label.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -Space.s),
            label.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.s),
            label.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -Space.s),
        ])
    }

    required init?(coder: NSCoder) { fatalError() }
}
