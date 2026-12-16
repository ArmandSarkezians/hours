// The day: one vertical list, a section per column (To-Do, each hour,
// Done), like the Mac app's narrow layout.
//
// - Tap a card to edit it; tap "Add a card" (or +) to add one.
// - Long-press and drag to move a card within or between hours; the list
//   scrolls by itself near the top and bottom edges.
// - Swipe right: done. Swipe left: tomorrow, delete.
// - The toolbar steps between days and opens long-running tasks.

import UIKit

private enum Row: Hashable {
    case card(Int64)
    /// The "Add a card" row at the end of each section; also the drop
    /// target of an empty section.
    case add(String)
}

final class BoardViewController: UIViewController {
    private let model = AppModel.shared
    private var collectionView: UICollectionView!
    private var dataSource: UICollectionViewDiffableDataSource<String, Row>!

    private var columns: [ColumnInfo] = []
    private var cards: [Int64: CardInfo] = [:]
    private var cardsByColumn: [String: [CardInfo]] = [:]
    /// Scroll to the current hour once per day shown.
    private var scrolledToNowFor: String?
    private var shownDay: String?
    private let haptics = UIImpactFeedbackGenerator(style: .light)

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        setUpCollectionView()
        setUpNavigation()
        NotificationCenter.default.addObserver(
            self, selector: #selector(reload), name: .hoursChanged, object: nil)
        reload()
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        scrollToNowIfNeeded()
    }

    // MARK: - Layout

    private func setUpCollectionView() {
        var config = UICollectionLayoutListConfiguration(appearance: .plain)
        config.showsSeparators = false
        config.headerMode = .supplementary
        config.backgroundColor = .systemBackground
        config.headerTopPadding = 0
        config.leadingSwipeActionsConfigurationProvider = { [weak self] path in
            self?.leadingSwipe(at: path)
        }
        config.trailingSwipeActionsConfigurationProvider = { [weak self] path in
            self?.trailingSwipe(at: path)
        }
        let layout = UICollectionViewCompositionalLayout { _, env in
            let section = NSCollectionLayoutSection.list(using: config, layoutEnvironment: env)
            // Cards and headers share one edge, Space.l from both sides.
            section.contentInsetsReference = .none
            section.supplementariesFollowContentInsets = true
            section.contentInsets = NSDirectionalEdgeInsets(top: 0, leading: Space.l, bottom: 0, trailing: Space.l)
            section.interGroupSpacing = Space.m
            // Headers scroll with their cards instead of sticking on top.
            section.boundarySupplementaryItems.forEach { $0.pinToVisibleBounds = false }
            return section
        }

        collectionView = UICollectionView(frame: view.bounds, collectionViewLayout: layout)
        collectionView.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        collectionView.delegate = self
        collectionView.dragDelegate = self
        collectionView.dropDelegate = self
        collectionView.dragInteractionEnabled = true
        collectionView.keyboardDismissMode = .onDrag
        collectionView.alwaysBounceVertical = true
        let refresh = UIRefreshControl()
        refresh.addTarget(self, action: #selector(pullToRefresh(_:)), for: .valueChanged)
        collectionView.refreshControl = refresh
        view.addSubview(collectionView)

        let cardCell = UICollectionView.CellRegistration<UICollectionViewListCell, CardInfo> { [weak self] cell, _, card in
            self?.configure(cell, with: card)
        }
        let addCell = UICollectionView.CellRegistration<UICollectionViewListCell, String> { cell, _, _ in
            cell.contentConfiguration = EmptySlotConfiguration()
            var background = UIBackgroundConfiguration.clear()
            background.cornerRadius = Radius.card
            background.strokeColor = .separator
            background.strokeWidth = 1
            background.strokeOutset = -0.5
            cell.backgroundConfiguration = background
        }
        dataSource = UICollectionViewDiffableDataSource<String, Row>(collectionView: collectionView) { [weak self] cv, path, row in
            switch row {
            case .card(let id):
                guard let card = self?.cards[id] else { return nil }
                return cv.dequeueConfiguredReusableCell(using: cardCell, for: path, item: card)
            case .add(let column):
                return cv.dequeueConfiguredReusableCell(using: addCell, for: path, item: column)
            }
        }

        let header = UICollectionView.SupplementaryRegistration<ColumnHeaderView>(
            elementKind: UICollectionView.elementKindSectionHeader
        ) { [weak self] view, _, path in
            guard let self, path.section < self.columns.count else { return }
            let column = self.columns[path.section]
            view.configure(column, count: self.cardsByColumn[column.key]?.count ?? 0, first: path.section == 0) { [weak self] in
                self?.addCard(to: column.key)
            }
        }
        dataSource.supplementaryViewProvider = { cv, _, path in
            cv.dequeueConfiguredReusableSupplementary(using: header, for: path)
        }
    }

    private func configure(_ cell: UICollectionViewListCell, with card: CardInfo) {
        let tint = Palette.tint(color(of: card.column))
        let summary = card.description
            .split(separator: "\n", omittingEmptySubsequences: true).first.map(String.init)
        cell.contentConfiguration = CardContentConfiguration(
            title: card.title.isEmpty ? "Untitled" : card.title,
            summary: summary,
            done: card.column == "done")

        var background = UIBackgroundConfiguration.clear()
        background.backgroundColor = tint.cardBackground
        background.cornerRadius = Radius.card
        cell.backgroundConfiguration = background
        cell.configurationUpdateHandler = { cell, state in
            guard var bg = cell.backgroundConfiguration else { return }
            bg.backgroundColor = state.isHighlighted || state.isSelected
                ? tint.cardPressed : tint.cardBackground
            cell.backgroundConfiguration = bg
        }
    }

    private func color(of column: String) -> String {
        columns.first { $0.key == column }?.color ?? "gray"
    }

    // MARK: - Navigation bar and toolbar

    private lazy var previousItem = UIBarButtonItem(
        image: UIImage(systemName: "chevron.left"), style: .plain, target: self, action: #selector(previousDay))
    private lazy var nextItem = UIBarButtonItem(
        image: UIImage(systemName: "chevron.right"), style: .plain, target: self, action: #selector(nextDay))
    private lazy var todayItem = UIBarButtonItem(
        title: "Today", style: .plain, target: self, action: #selector(goToday))

    private func setUpNavigation() {
        navigationItem.largeTitleDisplayMode = .always
        navigationController?.navigationBar.prefersLargeTitles = true

        let search = UISearchController(searchResultsController: SearchViewController())
        search.searchResultsUpdater = search.searchResultsController as? UISearchResultsUpdating
        search.searchBar.placeholder = "Search all cards"
        search.obscuresBackgroundDuringPresentation = true
        navigationItem.searchController = search
        navigationItem.hidesSearchBarWhenScrolling = true
        definesPresentationContext = true

        navigationItem.rightBarButtonItem = UIBarButtonItem(
            systemItem: .add, primaryAction: UIAction { [weak self] _ in self?.addCard(to: "todo") })

        let longRunning = UIBarButtonItem(
            image: UIImage(systemName: "tray.full"), style: .plain,
            target: self, action: #selector(showLongRunning))
        longRunning.accessibilityLabel = "Long-running"
        let flex = UIBarButtonItem.flexibleSpace()
        toolbarItems = [longRunning, flex, previousItem, todayItem, nextItem]
        navigationController?.isToolbarHidden = false
    }

    private func updateTitle() {
        let relative = DayFormat.relative(model.day, today: model.today)
        let near = ["Today", "Tomorrow", "Yesterday"].contains(relative)
        title = near ? relative : DayFormat.weekday(model.day)
        if #available(iOS 26.0, *) {
            navigationItem.subtitle = DayFormat.monthDay(model.day) + (near ? "" : " · " + relative)
        }
        todayItem.title = model.isToday ? "Today" : DayFormat.relative(model.day, today: model.today)
        todayItem.style = model.isToday ? .plain : .done
    }

    @objc private func previousDay() { haptics.impactOccurred(); model.shiftDay(by: -1) }
    @objc private func nextDay() { haptics.impactOccurred(); model.shiftDay(by: 1) }
    @objc private func goToday() {
        scrolledToNowFor = nil
        model.go(to: model.today)
        scrollToNowIfNeeded()
    }

    @objc private func showLongRunning() {
        let nav = UINavigationController(rootViewController: LongRunningViewController())
        if let sheet = nav.sheetPresentationController {
            sheet.detents = [.medium(), .large()]
            sheet.prefersGrabberVisible = true
            sheet.prefersScrollingExpandsWhenScrolledToEdge = false
        }
        present(nav, animated: true)
    }

    @objc private func pullToRefresh(_ control: UIRefreshControl) {
        model.sync.syncNow()
        _ = model.planner.reloadIfChanged()
        reload()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { control.endRefreshing() }
    }

    // MARK: - Data

    @objc func reload() {
        let dayChanged = shownDay != model.day
        shownDay = model.day
        updateTitle()
        columns = (try? model.planner.columns(day: model.day)) ?? []
        let dayCards = (try? model.planner.dayCards(day: model.day)) ?? []
        cards = Dictionary(uniqueKeysWithValues: dayCards.map { ($0.id, $0) })
        cardsByColumn = Dictionary(grouping: dayCards, by: \.column)

        var snapshot = NSDiffableDataSourceSnapshot<String, Row>()
        snapshot.appendSections(columns.map(\.key))
        for column in columns {
            let rows = (cardsByColumn[column.key] ?? []).map { Row.card($0.id) }
            // An empty hour shows one slot: tap to add, or drop a card on it.
            snapshot.appendItems(rows.isEmpty ? [.add(column.key)] : rows, toSection: column.key)
        }
        // Content may change without the id changing; refresh visible cells.
        snapshot.reconfigureItems(snapshot.itemIdentifiers.filter {
            if case .card = $0 { return true } else { return false }
        })
        snapshot.reloadSections(columns.map(\.key))
        dataSource.apply(snapshot, animatingDifferences: !dayChanged && view.window != nil)
        if dayChanged { collectionView.setContentOffset(CGPoint(x: 0, y: -collectionView.adjustedContentInset.top), animated: false) }
        scrollToNowIfNeeded()
    }

    private func scrollToNowIfNeeded() {
        guard view.window != nil, model.isToday, scrolledToNowFor != model.day,
              let index = columns.firstIndex(where: \.isNow), index > 1
        else { return }
        scrolledToNowFor = model.day
        // Keep To-Do in view above it when it fits: scroll to the hour before.
        let target = IndexPath(item: 0, section: index)
        collectionView.layoutIfNeeded()
        if let frame = collectionView.layoutAttributesForSupplementaryElement(
            ofKind: UICollectionView.elementKindSectionHeader, at: target)?.frame {
            let top = frame.minY - collectionView.adjustedContentInset.top
            let maxY = collectionView.contentSize.height - collectionView.bounds.height
                + collectionView.adjustedContentInset.bottom
            collectionView.setContentOffset(
                CGPoint(x: 0, y: max(-collectionView.adjustedContentInset.top, min(top, maxY))), animated: false)
        }
    }

    private func card(at path: IndexPath) -> CardInfo? {
        guard case .card(let id)? = dataSource.itemIdentifier(for: path) else { return nil }
        return cards[id]
    }

    // MARK: - Actions

    func addCard(to column: String) {
        present(CardEditorViewController.new(day: model.day, column: column), animated: true)
    }

    private func edit(_ card: CardInfo) {
        present(CardEditorViewController.edit(card), animated: true)
    }

    private func leadingSwipe(at path: IndexPath) -> UISwipeActionsConfiguration? {
        guard let card = card(at: path) else { return nil }
        let isDone = card.column == "done"
        let action = UIContextualAction(style: .normal, title: isDone ? "Undo" : "Done") { [weak self] _, _, finish in
            UINotificationFeedbackGenerator().notificationOccurred(.success)
            self?.model.toggleDone(card)
            finish(true)
        }
        action.image = UIImage(systemName: isDone ? "arrow.uturn.backward" : "checkmark")
        action.backgroundColor = Palette.tint("green").accent
        let config = UISwipeActionsConfiguration(actions: [action])
        config.performsFirstActionWithFullSwipe = true
        return config
    }

    private func trailingSwipe(at path: IndexPath) -> UISwipeActionsConfiguration? {
        guard let card = card(at: path) else { return nil }
        let delete = UIContextualAction(style: .destructive, title: "Delete") { [weak self] _, _, finish in
            self?.model.delete(card)
            finish(true)
        }
        delete.image = UIImage(systemName: "trash")
        let tomorrow = UIContextualAction(style: .normal, title: "Tomorrow") { [weak self] _, _, finish in
            self?.haptics.impactOccurred()
            self?.model.sendToTomorrow(card)
            finish(true)
        }
        tomorrow.image = UIImage(systemName: "arrow.right")
        tomorrow.backgroundColor = Palette.tint("blue").accent
        let config = UISwipeActionsConfiguration(actions: [delete, tomorrow])
        config.performsFirstActionWithFullSwipe = false
        return config
    }

    // MARK: - Hardware keyboard (iPad, or a keyboard on iPhone)

    override var keyCommands: [UIKeyCommand]? {
        [
            UIKeyCommand(title: "New Card", action: #selector(newCardKey), input: "n", modifierFlags: .command),
            UIKeyCommand(title: "Previous Day", action: #selector(previousDay), input: "["),
            UIKeyCommand(title: "Next Day", action: #selector(nextDay), input: "]"),
            UIKeyCommand(title: "Today", action: #selector(goToday), input: "t", modifierFlags: .command),
            UIKeyCommand(title: "Search", action: #selector(searchKey), input: "f", modifierFlags: .command),
            UIKeyCommand(title: "Undo", action: #selector(undoKey), input: "z", modifierFlags: .command),
            UIKeyCommand(title: "Redo", action: #selector(redoKey), input: "z", modifierFlags: [.command, .shift]),
        ]
    }

    @objc private func newCardKey() { addCard(to: "todo") }
    @objc private func searchKey() { navigationItem.searchController?.searchBar.becomeFirstResponder() }
    @objc private func undoKey() { if model.planner.undo() { model.changed() } }
    @objc private func redoKey() { if model.planner.redo() { model.changed() } }

    override func motionEnded(_ motion: UIEvent.EventSubtype, with event: UIEvent?) {
        // Shake to undo, as across iOS.
        guard motion == .motionShake else { return }
        let alert = UIAlertController(title: "Undo last change?", message: nil, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: "Cancel", style: .cancel))
        alert.addAction(UIAlertAction(title: "Undo", style: .default) { [weak self] _ in self?.undoKey() })
        present(alert, animated: true)
    }
}

// MARK: - Selection and menus

extension BoardViewController: UICollectionViewDelegate {
    func collectionView(_ collectionView: UICollectionView, didSelectItemAt path: IndexPath) {
        collectionView.deselectItem(at: path, animated: true)
        switch dataSource.itemIdentifier(for: path) {
        case .card(let id)?: if let card = cards[id] { edit(card) }
        case .add(let column)?: addCard(to: column)
        case nil: break
        }
    }

    func collectionView(
        _ collectionView: UICollectionView, contextMenuConfigurationForItemsAt paths: [IndexPath], point: CGPoint
    ) -> UIContextMenuConfiguration? {
        guard let path = paths.first, let card = card(at: path) else { return nil }
        return UIContextMenuConfiguration(actionProvider: { [weak self] _ in
            guard let self else { return nil }
            let isDone = card.column == "done"
            return UIMenu(children: [
                UIAction(title: "Edit", image: UIImage(systemName: "pencil")) { _ in self.edit(card) },
                UIAction(title: isDone ? "Not Done" : "Done", image: UIImage(systemName: isDone ? "arrow.uturn.backward" : "checkmark")) { _ in
                    self.model.toggleDone(card)
                },
                UIAction(title: "Tomorrow", image: UIImage(systemName: "arrow.right")) { _ in
                    self.model.sendToTomorrow(card)
                },
                UIAction(title: "Move to Long-running", image: UIImage(systemName: "tray.and.arrow.down")) { _ in
                    self.model.moveToLongRunning(card)
                },
                UIMenu(options: .displayInline, children: [
                    UIAction(title: "Delete", image: UIImage(systemName: "trash"), attributes: .destructive) { _ in
                        self.model.delete(card)
                    },
                ]),
            ])
        })
    }
}

// MARK: - Drag and drop

extension BoardViewController: UICollectionViewDragDelegate, UICollectionViewDropDelegate {
    func collectionView(
        _ collectionView: UICollectionView, itemsForBeginning session: UIDragSession, at path: IndexPath
    ) -> [UIDragItem] {
        guard let card = card(at: path) else { return [] }
        haptics.impactOccurred()
        let provider = NSItemProvider(object: card.title as NSString)
        let item = UIDragItem(itemProvider: provider)
        item.localObject = card.id
        return [item]
    }

    func collectionView(_ collectionView: UICollectionView, dragPreviewParametersForItemAt path: IndexPath) -> UIDragPreviewParameters? {
        roundedPreview(at: path)
    }

    func collectionView(_ collectionView: UICollectionView, dropPreviewParametersForItemAt path: IndexPath) -> UIDragPreviewParameters? {
        roundedPreview(at: path)
    }

    private func roundedPreview(at path: IndexPath) -> UIDragPreviewParameters? {
        guard let cell = collectionView.cellForItem(at: path) else { return nil }
        let params = UIDragPreviewParameters()
        params.visiblePath = UIBezierPath(roundedRect: cell.bounds, cornerRadius: 10)
        return params
    }

    func collectionView(_ collectionView: UICollectionView, dragSessionAllowsMoveOperation session: UIDragSession) -> Bool {
        true
    }

    func collectionView(_ collectionView: UICollectionView, dragSessionIsRestrictedToDraggingApplication session: UIDragSession) -> Bool {
        true
    }

    func collectionView(
        _ collectionView: UICollectionView, dropSessionDidUpdate session: UIDropSession,
        withDestinationIndexPath path: IndexPath?
    ) -> UICollectionViewDropProposal {
        guard session.localDragSession != nil else { return UICollectionViewDropProposal(operation: .forbidden) }
        return UICollectionViewDropProposal(operation: .move, intent: .insertAtDestinationIndexPath)
    }

    func collectionView(_ collectionView: UICollectionView, performDropWith coordinator: UICollectionViewDropCoordinator) {
        guard let item = coordinator.items.first,
              let id = item.dragItem.localObject as? Int64,
              let target = coordinator.destinationIndexPath ?? lastPath(near: coordinator.session.location(in: collectionView)),
              target.section < columns.count
        else { return }
        let column = columns[target.section].key
        // The card the dropped one goes before, skipping the card itself.
        let siblings = (cardsByColumn[column] ?? []).filter { $0.id != id }
        // The destination is the card's final index, so in the list without
        // the card it is exactly the slot to insert at.
        let index = max(0, target.item)
        let before = index < siblings.count ? siblings[index].id : nil
        try? model.planner.moveCard(id: id, day: model.day, column: column, before: before)
        haptics.impactOccurred()
        model.changed()
    }

    /// Dropped in the gap below a section: append to the nearest section.
    private func lastPath(near point: CGPoint) -> IndexPath? {
        let section = collectionView.indexPathsForVisibleSupplementaryElements(
            ofKind: UICollectionView.elementKindSectionHeader
        )
        .filter { path in
            (collectionView.layoutAttributesForSupplementaryElement(
                ofKind: UICollectionView.elementKindSectionHeader, at: path)?.frame.minY ?? .infinity) <= point.y
        }
        .map(\.section).max()
        guard let section else { return nil }
        return IndexPath(item: cardsByColumn[columns[section].key]?.count ?? 0, section: section)
    }
}

// MARK: - Section header

final class ColumnHeaderView: UICollectionReusableView {
    private let pill = PaddedLabel()
    private let count = UILabel()
    private let now = PaddedLabel()
    private let add = UIButton(type: .system)
    private var onAdd: (() -> Void)?
    private var top: NSLayoutConstraint!

    override init(frame: CGRect) {
        super.init(frame: frame)
        pill.font = .systemFont(ofSize: 13, weight: .semibold)
        pill.insets = UIEdgeInsets(top: Space.xs, left: Space.m, bottom: Space.xs, right: Space.m)
        pill.layer.cornerRadius = Radius.pill
        pill.layer.cornerCurve = .continuous
        pill.layer.masksToBounds = true

        count.font = .monospacedDigitSystemFont(ofSize: 13, weight: .medium)
        count.textColor = .tertiaryLabel

        now.text = "NOW"
        now.font = .systemFont(ofSize: 10, weight: .bold)
        now.textColor = .white
        now.backgroundColor = .systemRed
        now.insets = UIEdgeInsets(top: 2, left: 6, bottom: 2, right: 6)
        now.layer.cornerRadius = 8
        now.layer.cornerCurve = .continuous
        now.layer.masksToBounds = true

        var button = UIButton.Configuration.plain()
        button.image = UIImage(systemName: "plus", withConfiguration: UIImage.SymbolConfiguration(pointSize: 14, weight: .medium))
        button.baseForegroundColor = .tertiaryLabel
        button.contentInsets = .zero
        add.configuration = button
        add.accessibilityLabel = "Add card"
        add.addAction(UIAction { [weak self] _ in self?.onAdd?() }, for: .touchUpInside)

        let stack = UIStackView(arrangedSubviews: [pill, count, now, UIView(), add])
        stack.spacing = Space.m
        stack.alignment = .center
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        top = stack.topAnchor.constraint(equalTo: topAnchor, constant: Space.xl)
        NSLayoutConstraint.activate([
            top,
            stack.leadingAnchor.constraint(equalTo: leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: trailingAnchor),
            stack.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -Space.m),
            add.widthAnchor.constraint(equalToConstant: 28),
            add.heightAnchor.constraint(equalToConstant: 28),
        ])
    }

    required init?(coder: NSCoder) { fatalError() }

    func configure(_ column: ColumnInfo, count cards: Int, first: Bool, onAdd: @escaping () -> Void) {
        let tint = Palette.tint(column.color)
        pill.text = column.title
        pill.backgroundColor = tint.pillBackground
        pill.textColor = tint.pillText
        count.text = cards > 0 ? "\(cards)" : nil
        count.isHidden = cards == 0
        now.isHidden = !column.isNow
        // An empty hour has its own "Add a card" slot.
        add.isHidden = cards == 0
        top.constant = first ? Space.m : Space.xl
        self.onAdd = onAdd
    }
}

final class PaddedLabel: UILabel {
    var insets = UIEdgeInsets(top: 3, left: 8, bottom: 3, right: 8) {
        didSet { invalidateIntrinsicContentSize() }
    }
    override func drawText(in rect: CGRect) { super.drawText(in: rect.inset(by: insets)) }
    override var intrinsicContentSize: CGSize {
        let size = super.intrinsicContentSize
        return CGSize(width: size.width + insets.left + insets.right, height: size.height + insets.top + insets.bottom)
    }
}
