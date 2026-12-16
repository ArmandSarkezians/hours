// Long-running tasks (the Mac app's sidebar), in a sheet. Swipe right to
// move one onto the day on screen.

import UIKit

final class LongRunningViewController: UITableViewController {
    private let model = AppModel.shared
    private var cards: [CardInfo] = []

    override func viewDidLoad() {
        super.viewDidLoad()
        title = "Long-running"
        tableView.register(UITableViewCell.self, forCellReuseIdentifier: "card")
        navigationItem.rightBarButtonItem = UIBarButtonItem(
            systemItem: .add, primaryAction: UIAction { [weak self] _ in
                self?.present(CardEditorViewController.new(day: nil, column: "sidebar"), animated: true)
            })
        navigationItem.leftBarButtonItem = UIBarButtonItem(
            systemItem: .close, primaryAction: UIAction { [weak self] _ in self?.dismiss(animated: true) })
        tableView.dragInteractionEnabled = true
        NotificationCenter.default.addObserver(self, selector: #selector(reload), name: .hoursChanged, object: nil)
        reload()
    }

    @objc private func reload() {
        cards = model.planner.sidebar()
        tableView.reloadData()
        tableView.backgroundView = cards.isEmpty ? emptyLabel() : nil
    }

    private func emptyLabel() -> UILabel {
        let label = UILabel()
        label.text = "No long-running tasks.\nAdd one with +, or move a card here from its menu."
        label.numberOfLines = 0
        label.textAlignment = .center
        label.textColor = .secondaryLabel
        label.font = .preferredFont(forTextStyle: .subheadline)
        return label
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int { cards.count }

    override func tableView(_ tableView: UITableView, cellForRowAt path: IndexPath) -> UITableViewCell {
        let cell = tableView.dequeueReusableCell(withIdentifier: "card", for: path)
        let card = cards[path.row]
        var content = UIListContentConfiguration.subtitleCell()
        content.text = card.title.isEmpty ? "Untitled" : card.title
        content.secondaryText = card.description.split(separator: "\n").first.map(String.init)
        content.secondaryTextProperties.color = .secondaryLabel
        content.image = UIImage(systemName: "circle.fill")
        content.imageProperties.tintColor = Palette.tint("gray").accent
        content.imageProperties.preferredSymbolConfiguration = .init(pointSize: 7)
        cell.contentConfiguration = content
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt path: IndexPath) {
        tableView.deselectRow(at: path, animated: true)
        present(CardEditorViewController.edit(cards[path.row]), animated: true)
    }

    override func tableView(_ tableView: UITableView, leadingSwipeActionsConfigurationForRowAt path: IndexPath) -> UISwipeActionsConfiguration? {
        let card = cards[path.row]
        let action = UIContextualAction(style: .normal, title: "To Day") { [weak self] _, _, finish in
            UIImpactFeedbackGenerator(style: .light).impactOccurred()
            self?.model.moveToDay(card)
            finish(true)
        }
        action.image = UIImage(systemName: "calendar.badge.plus")
        action.backgroundColor = Palette.tint("green").accent
        return UISwipeActionsConfiguration(actions: [action])
    }

    override func tableView(_ tableView: UITableView, trailingSwipeActionsConfigurationForRowAt path: IndexPath) -> UISwipeActionsConfiguration? {
        let card = cards[path.row]
        let delete = UIContextualAction(style: .destructive, title: "Delete") { [weak self] _, _, finish in
            self?.model.delete(card)
            finish(true)
        }
        delete.image = UIImage(systemName: "trash")
        return UISwipeActionsConfiguration(actions: [delete])
    }

    // Reorder by dragging.
    override func tableView(_ tableView: UITableView, canMoveRowAt path: IndexPath) -> Bool { true }

    override func tableView(_ tableView: UITableView, moveRowAt from: IndexPath, to: IndexPath) {
        let card = cards.remove(at: from.row)
        let before = to.row < cards.count ? cards[to.row].id : nil
        cards.insert(card, at: to.row)
        try? model.planner.moveCard(id: card.id, day: nil, column: "sidebar", before: before)
        model.changed()
    }
}

extension LongRunningViewController: UITableViewDragDelegate {
    func tableView(_ tableView: UITableView, itemsForBeginning session: UIDragSession, at path: IndexPath) -> [UIDragItem] {
        let item = UIDragItem(itemProvider: NSItemProvider(object: cards[path.row].title as NSString))
        item.localObject = cards[path.row].id
        return [item]
    }
}
