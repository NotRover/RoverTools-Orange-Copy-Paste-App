import React from "react";
import { pinPath } from "./components/cardIcons";
import { materialIcon, type IconData, type IconProps } from "./materialIcon";
import i_rocket from "@iconify-icons/material-symbols/rocket-launch-rounded";
import i_work from "@iconify-icons/material-symbols/work-rounded";
import i_home from "@iconify-icons/material-symbols/home-rounded";
import i_groups from "@iconify-icons/material-symbols/groups-rounded";
import i_school from "@iconify-icons/material-symbols/school-rounded";
import i_code from "@iconify-icons/material-symbols/code-rounded";
import i_idea from "@iconify-icons/material-symbols/emoji-objects-rounded";
import i_bolt from "@iconify-icons/material-symbols/bolt-rounded";
import i_star from "@iconify-icons/material-symbols/star-rounded";
import i_heart from "@iconify-icons/material-symbols/favorite-rounded";
import i_sparkle from "@iconify-icons/material-symbols/auto-awesome-rounded";
import i_bookmark from "@iconify-icons/material-symbols/bookmark-rounded";
import i_coffee from "@iconify-icons/material-symbols/coffee-rounded";
import i_food from "@iconify-icons/material-symbols/restaurant-rounded";
import i_shopping from "@iconify-icons/material-symbols/shopping-bag-rounded";
import i_fitness from "@iconify-icons/material-symbols/fitness-center-rounded";
import i_games from "@iconify-icons/material-symbols/sports-esports-rounded";
import i_music from "@iconify-icons/material-symbols/music-note-rounded";
import i_camera from "@iconify-icons/material-symbols/photo-camera-rounded";
import i_palette from "@iconify-icons/material-symbols/palette-rounded";
import i_flight from "@iconify-icons/material-symbols/flight-rounded";
import i_eco from "@iconify-icons/material-symbols/eco-rounded";
import i_forest from "@iconify-icons/material-symbols/forest-rounded";
import i_pets from "@iconify-icons/material-symbols/pets-rounded";
import i_fire from "@iconify-icons/material-symbols/local-fire-department-rounded";
import i_diamond from "@iconify-icons/material-symbols/diamond-rounded";
import i_chat from "@iconify-icons/material-symbols/chat-bubble-rounded";
import i_mail from "@iconify-icons/material-symbols/mail-rounded";
import i_calendar from "@iconify-icons/material-symbols/calendar-today-rounded";
import i_book from "@iconify-icons/material-symbols/menu-book-rounded";
import i_terminal from "@iconify-icons/material-symbols/terminal-rounded";
import i_science from "@iconify-icons/material-symbols/science-rounded";
import i_brush from "@iconify-icons/material-symbols/brush-rounded";
import i_puzzle from "@iconify-icons/material-symbols/extension-rounded";
import i_lock from "@iconify-icons/material-symbols/lock-rounded";
import i_key from "@iconify-icons/material-symbols/key-rounded";
import i_cloud from "@iconify-icons/material-symbols/cloud-rounded";
import i_globe from "@iconify-icons/material-symbols/public-rounded";
import i_flag from "@iconify-icons/material-symbols/flag-rounded";
import i_trophy from "@iconify-icons/material-symbols/trophy-rounded";
import i_gift from "@iconify-icons/material-symbols/redeem-rounded";
import i_savings from "@iconify-icons/material-symbols/savings-rounded";
import i_store from "@iconify-icons/material-symbols/storefront-rounded";
import i_box from "@iconify-icons/material-symbols/inventory-2-rounded";
import i_health from "@iconify-icons/material-symbols/health-and-safety-rounded";
import i_baby from "@iconify-icons/material-symbols/child-care-rounded";
import i_car from "@iconify-icons/material-symbols/directions-car-rounded";
import i_beach from "@iconify-icons/material-symbols/beach-access-rounded";
import i_anchor from "@iconify-icons/material-symbols/anchor-rounded";
import i_sun from "@iconify-icons/material-symbols/wb-sunny-rounded";
import i_moon from "@iconify-icons/material-symbols/dark-mode-rounded";
import i_movie from "@iconify-icons/material-symbols/movie-rounded";
import i_tag from "@iconify-icons/material-symbols/label-rounded";
import i_link from "@iconify-icons/material-symbols/link-rounded";
import i_image from "@iconify-icons/material-symbols/image-rounded";
import i_video from "@iconify-icons/material-symbols/videocam-rounded";
import i_mic from "@iconify-icons/material-symbols/mic-rounded";
import i_headphones from "@iconify-icons/material-symbols/headphones-rounded";
import i_doc from "@iconify-icons/material-symbols/description-rounded";
import i_article from "@iconify-icons/material-symbols/article-rounded";
import i_folder from "@iconify-icons/material-symbols/folder-rounded";
import i_note from "@iconify-icons/material-symbols/sticky-note-2-rounded";
import i_paste from "@iconify-icons/material-symbols/content-paste-rounded";
import i_checklist from "@iconify-icons/material-symbols/checklist-rounded";
import i_done from "@iconify-icons/material-symbols/task-alt-rounded";
import i_clock from "@iconify-icons/material-symbols/schedule-rounded";
import i_alarm from "@iconify-icons/material-symbols/alarm-rounded";
import i_event from "@iconify-icons/material-symbols/event-rounded";
import i_timer from "@iconify-icons/material-symbols/timer-rounded";
import i_bell from "@iconify-icons/material-symbols/notifications-rounded";
import i_warning from "@iconify-icons/material-symbols/warning-rounded";
import i_info from "@iconify-icons/material-symbols/info-rounded";
import i_question from "@iconify-icons/material-symbols/help-rounded";
import i_bug from "@iconify-icons/material-symbols/bug-report-rounded";
import i_build from "@iconify-icons/material-symbols/build-rounded";
import i_settings from "@iconify-icons/material-symbols/settings-rounded";
import i_data from "@iconify-icons/material-symbols/data-object-rounded";
import i_database from "@iconify-icons/material-symbols/storage-rounded";
import i_server from "@iconify-icons/material-symbols/dns-rounded";
import i_api from "@iconify-icons/material-symbols/api-rounded";
import i_wifi from "@iconify-icons/material-symbols/wifi-rounded";
import i_phone from "@iconify-icons/material-symbols/mobile-rounded";
import i_laptop from "@iconify-icons/material-symbols/laptop-mac-rounded";
import i_desktop from "@iconify-icons/material-symbols/desktop-windows-rounded";
import i_keyboard from "@iconify-icons/material-symbols/keyboard-rounded";
import i_qr from "@iconify-icons/material-symbols/qr-code-rounded";
import i_robot from "@iconify-icons/material-symbols/smart-toy-rounded";
import i_brain from "@iconify-icons/material-symbols/psychology-rounded";
import i_cart from "@iconify-icons/material-symbols/shopping-cart-rounded";
import i_money from "@iconify-icons/material-symbols/attach-money-rounded";
import i_receipt from "@iconify-icons/material-symbols/receipt-long-rounded";
import i_card from "@iconify-icons/material-symbols/credit-card-rounded";
import i_bank from "@iconify-icons/material-symbols/account-balance-rounded";
import i_trend from "@iconify-icons/material-symbols/trending-up-rounded";
import i_chart from "@iconify-icons/material-symbols/bar-chart-rounded";
import i_forum from "@iconify-icons/material-symbols/forum-rounded";
import i_send from "@iconify-icons/material-symbols/send-rounded";
import i_contact from "@iconify-icons/material-symbols/contact-phone-rounded";
import i_person from "@iconify-icons/material-symbols/person-rounded";
import i_thumb from "@iconify-icons/material-symbols/thumb-up-rounded";
import i_eye from "@iconify-icons/material-symbols/visibility-rounded";
import i_verified from "@iconify-icons/material-symbols/verified-rounded";
import i_shield from "@iconify-icons/material-symbols/shield-rounded";
import i_fingerprint from "@iconify-icons/material-symbols/fingerprint-rounded";
import i_password from "@iconify-icons/material-symbols/password-rounded";
import i_place from "@iconify-icons/material-symbols/location-on-rounded";
import i_map from "@iconify-icons/material-symbols/map-rounded";
import i_explore from "@iconify-icons/material-symbols/explore-rounded";
import i_train from "@iconify-icons/material-symbols/train-rounded";
import i_bike from "@iconify-icons/material-symbols/directions-bike-rounded";
import i_hotel from "@iconify-icons/material-symbols/hotel-rounded";
import i_cafe from "@iconify-icons/material-symbols/local-cafe-rounded";
import i_drink from "@iconify-icons/material-symbols/local-bar-rounded";
import i_cake from "@iconify-icons/material-symbols/cake-rounded";
import i_pizza from "@iconify-icons/material-symbols/local-pizza-rounded";
import i_spa from "@iconify-icons/material-symbols/spa-rounded";
import i_soccer from "@iconify-icons/material-symbols/sports-soccer-rounded";
import i_hiking from "@iconify-icons/material-symbols/hiking-rounded";
import i_water from "@iconify-icons/material-symbols/water-rounded";
import i_snow from "@iconify-icons/material-symbols/ac-unit-rounded";
import i_storm from "@iconify-icons/material-symbols/thunderstorm-rounded";
import i_flower from "@iconify-icons/material-symbols/local-florist-rounded";
import i_handyman from "@iconify-icons/material-symbols/handyman-rounded";
import i_hospital from "@iconify-icons/material-symbols/local-hospital-rounded";
import i_pill from "@iconify-icons/material-symbols/medication-rounded";
import i_party from "@iconify-icons/material-symbols/celebration-rounded";
import i_story from "@iconify-icons/material-symbols/auto-stories-rounded";
import i_draw from "@iconify-icons/material-symbols/draw-rounded";
import i_edit from "@iconify-icons/material-symbols/edit-rounded";
import i_translate from "@iconify-icons/material-symbols/translate-rounded";
import i_quote from "@iconify-icons/material-symbols/format-quote-rounded";
import i_hash from "@iconify-icons/material-symbols/tag-rounded";
import i_category from "@iconify-icons/material-symbols/category-rounded";
import i_layers from "@iconify-icons/material-symbols/layers-rounded";
import i_archive from "@iconify-icons/material-symbols/archive-rounded";
import i_inbox from "@iconify-icons/material-symbols/inbox-rounded";
import i_download from "@iconify-icons/material-symbols/download-rounded";
import i_upload from "@iconify-icons/material-symbols/upload-rounded";
import i_history from "@iconify-icons/material-symbols/history-rounded";
import i_recycle from "@iconify-icons/material-symbols/recycling-rounded";
import i_legal from "@iconify-icons/material-symbols/gavel-rounded";
import i_handshake from "@iconify-icons/material-symbols/handshake-rounded";
import i_hub from "@iconify-icons/material-symbols/hub-rounded";
import i_tree from "@iconify-icons/material-symbols/account-tree-rounded";
import i_route from "@iconify-icons/material-symbols/route-rounded";
import i_family from "@iconify-icons/material-symbols/family-restroom-rounded";
import i_backpack from "@iconify-icons/material-symbols/backpack-rounded";
import i_clothes from "@iconify-icons/material-symbols/checkroom-rounded";
import i_watch from "@iconify-icons/material-symbols/watch-rounded";
import i_casino from "@iconify-icons/material-symbols/casino-rounded";
import i_toys from "@iconify-icons/material-symbols/toys-rounded";

/**
 * The icons a group or a label can wear: Material Symbols, Rounded, filled.
 * Every icon is its own import, so only these reach the bundle. The keys are
 * stored (on the server for groups, in roaming settings for labels): never
 * rename one, and add new icons at the end, since groups with no choice take
 * one of the first AUTO_ICONS (looks.ts).
 */

/** Without a size a mark fills the frame it is in, by its text size. */
/*#__NO_SIDE_EFFECTS__*/
function mark(data: IconData): React.FC<IconProps> {
  return materialIcon(data, "1em");
}

/** The app's own pin, not Material's. */
const pinData = {
  body: `<path fill="currentColor" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="${pinPath}"/>`,
};

/** What the picker sorts the icons by, in the order it shows them. */
export const LOOK_TOPICS = [
  "People",
  "Work",
  "Tech",
  "Fun",
  "Travel",
  "Life",
  "Nature",
  "Money",
  "Signs",
] as const;

export type LookTopic = (typeof LOOK_TOPICS)[number];

export const LOOK_ICONS: { key: string; topic: LookTopic; label: string; Icon: React.FC<IconProps> }[] = [
  { key: "rocket", topic: "Signs", label: "Rocket", Icon: mark(i_rocket) },
  { key: "work", topic: "Work", label: "Work", Icon: mark(i_work) },
  { key: "home", topic: "Travel", label: "Home", Icon: mark(i_home) },
  { key: "groups", topic: "People", label: "People", Icon: mark(i_groups) },
  { key: "school", topic: "Work", label: "School", Icon: mark(i_school) },
  { key: "code", topic: "Tech", label: "Code", Icon: mark(i_code) },
  { key: "idea", topic: "Signs", label: "Idea", Icon: mark(i_idea) },
  { key: "bolt", topic: "Signs", label: "Bolt", Icon: mark(i_bolt) },
  { key: "star", topic: "Signs", label: "Star", Icon: mark(i_star) },
  { key: "heart", topic: "People", label: "Heart", Icon: mark(i_heart) },
  { key: "sparkle", topic: "Signs", label: "Sparkle", Icon: mark(i_sparkle) },
  { key: "bookmark", topic: "Signs", label: "Bookmark", Icon: mark(i_bookmark) },
  { key: "coffee", topic: "Life", label: "Coffee", Icon: mark(i_coffee) },
  { key: "food", topic: "Life", label: "Food", Icon: mark(i_food) },
  { key: "shopping", topic: "Money", label: "Shopping", Icon: mark(i_shopping) },
  { key: "fitness", topic: "Fun", label: "Fitness", Icon: mark(i_fitness) },
  { key: "games", topic: "Fun", label: "Games", Icon: mark(i_games) },
  { key: "music", topic: "Fun", label: "Music", Icon: mark(i_music) },
  { key: "camera", topic: "Fun", label: "Camera", Icon: mark(i_camera) },
  { key: "palette", topic: "Fun", label: "Art", Icon: mark(i_palette) },
  { key: "flight", topic: "Travel", label: "Travel", Icon: mark(i_flight) },
  { key: "eco", topic: "Nature", label: "Leaf", Icon: mark(i_eco) },
  { key: "forest", topic: "Nature", label: "Forest", Icon: mark(i_forest) },
  { key: "pets", topic: "Nature", label: "Pets", Icon: mark(i_pets) },
  { key: "fire", topic: "Nature", label: "Fire", Icon: mark(i_fire) },
  { key: "diamond", topic: "Signs", label: "Diamond", Icon: mark(i_diamond) },
  { key: "chat", topic: "People", label: "Chat", Icon: mark(i_chat) },
  { key: "mail", topic: "People", label: "Mail", Icon: mark(i_mail) },
  { key: "calendar", topic: "Work", label: "Calendar", Icon: mark(i_calendar) },
  { key: "book", topic: "Work", label: "Book", Icon: mark(i_book) },
  { key: "terminal", topic: "Tech", label: "Terminal", Icon: mark(i_terminal) },
  { key: "science", topic: "Signs", label: "Science", Icon: mark(i_science) },
  { key: "brush", topic: "Fun", label: "Design", Icon: mark(i_brush) },
  { key: "puzzle", topic: "Fun", label: "Puzzle", Icon: mark(i_puzzle) },
  { key: "lock", topic: "Tech", label: "Lock", Icon: mark(i_lock) },
  { key: "key", topic: "Tech", label: "Key", Icon: mark(i_key) },
  { key: "cloud", topic: "Tech", label: "Cloud", Icon: mark(i_cloud) },
  { key: "globe", topic: "Travel", label: "Globe", Icon: mark(i_globe) },
  { key: "flag", topic: "Signs", label: "Flag", Icon: mark(i_flag) },
  { key: "trophy", topic: "Fun", label: "Trophy", Icon: mark(i_trophy) },
  { key: "gift", topic: "People", label: "Gift", Icon: mark(i_gift) },
  { key: "savings", topic: "Money", label: "Savings", Icon: mark(i_savings) },
  { key: "store", topic: "Money", label: "Store", Icon: mark(i_store) },
  { key: "box", topic: "Work", label: "Box", Icon: mark(i_box) },
  { key: "health", topic: "Life", label: "Health", Icon: mark(i_health) },
  { key: "baby", topic: "People", label: "Baby", Icon: mark(i_baby) },
  { key: "car", topic: "Travel", label: "Car", Icon: mark(i_car) },
  { key: "beach", topic: "Travel", label: "Beach", Icon: mark(i_beach) },
  { key: "anchor", topic: "Travel", label: "Anchor", Icon: mark(i_anchor) },
  { key: "sun", topic: "Nature", label: "Sun", Icon: mark(i_sun) },
  { key: "moon", topic: "Nature", label: "Moon", Icon: mark(i_moon) },
  { key: "movie", topic: "Fun", label: "Movies", Icon: mark(i_movie) },
  { key: "tag", topic: "Signs", label: "Tag", Icon: mark(i_tag) },
  { key: "link", topic: "Tech", label: "Link", Icon: mark(i_link) },
  { key: "image", topic: "Fun", label: "Image", Icon: mark(i_image) },
  { key: "video", topic: "Fun", label: "Video", Icon: mark(i_video) },
  { key: "mic", topic: "People", label: "Voice", Icon: mark(i_mic) },
  { key: "headphones", topic: "Fun", label: "Audio", Icon: mark(i_headphones) },
  { key: "doc", topic: "Work", label: "Document", Icon: mark(i_doc) },
  { key: "article", topic: "Work", label: "Article", Icon: mark(i_article) },
  { key: "folder", topic: "Work", label: "Folder", Icon: mark(i_folder) },
  { key: "note", topic: "Work", label: "Note", Icon: mark(i_note) },
  { key: "paste", topic: "Work", label: "Clipboard", Icon: mark(i_paste) },
  { key: "checklist", topic: "Work", label: "Checklist", Icon: mark(i_checklist) },
  { key: "done", topic: "Work", label: "Done", Icon: mark(i_done) },
  { key: "pin", topic: "Work", label: "Pin", Icon: mark(pinData) },
  { key: "clock", topic: "Work", label: "Time", Icon: mark(i_clock) },
  { key: "alarm", topic: "Work", label: "Alarm", Icon: mark(i_alarm) },
  { key: "event", topic: "Work", label: "Event", Icon: mark(i_event) },
  { key: "timer", topic: "Work", label: "Timer", Icon: mark(i_timer) },
  { key: "bell", topic: "Work", label: "Reminder", Icon: mark(i_bell) },
  { key: "warning", topic: "Signs", label: "Warning", Icon: mark(i_warning) },
  { key: "info", topic: "Signs", label: "Info", Icon: mark(i_info) },
  { key: "question", topic: "Signs", label: "Question", Icon: mark(i_question) },
  { key: "bug", topic: "Tech", label: "Bug", Icon: mark(i_bug) },
  { key: "build", topic: "Tech", label: "Tools", Icon: mark(i_build) },
  { key: "settings", topic: "Tech", label: "Settings", Icon: mark(i_settings) },
  { key: "data", topic: "Tech", label: "Data", Icon: mark(i_data) },
  { key: "database", topic: "Tech", label: "Database", Icon: mark(i_database) },
  { key: "server", topic: "Tech", label: "Server", Icon: mark(i_server) },
  { key: "api", topic: "Tech", label: "API", Icon: mark(i_api) },
  { key: "wifi", topic: "Tech", label: "Network", Icon: mark(i_wifi) },
  { key: "phone", topic: "Tech", label: "Phone", Icon: mark(i_phone) },
  { key: "laptop", topic: "Tech", label: "Laptop", Icon: mark(i_laptop) },
  { key: "desktop", topic: "Tech", label: "Desktop", Icon: mark(i_desktop) },
  { key: "keyboard", topic: "Tech", label: "Keyboard", Icon: mark(i_keyboard) },
  { key: "qr", topic: "Tech", label: "QR code", Icon: mark(i_qr) },
  { key: "robot", topic: "Tech", label: "AI", Icon: mark(i_robot) },
  { key: "brain", topic: "Tech", label: "Thinking", Icon: mark(i_brain) },
  { key: "cart", topic: "Money", label: "Cart", Icon: mark(i_cart) },
  { key: "money", topic: "Money", label: "Money", Icon: mark(i_money) },
  { key: "receipt", topic: "Money", label: "Receipt", Icon: mark(i_receipt) },
  { key: "card", topic: "Money", label: "Card", Icon: mark(i_card) },
  { key: "bank", topic: "Money", label: "Bank", Icon: mark(i_bank) },
  { key: "trend", topic: "Money", label: "Growth", Icon: mark(i_trend) },
  { key: "chart", topic: "Money", label: "Chart", Icon: mark(i_chart) },
  { key: "forum", topic: "People", label: "Discussion", Icon: mark(i_forum) },
  { key: "send", topic: "People", label: "Send", Icon: mark(i_send) },
  { key: "contact", topic: "People", label: "Contact", Icon: mark(i_contact) },
  { key: "person", topic: "People", label: "Person", Icon: mark(i_person) },
  { key: "thumb", topic: "People", label: "Like", Icon: mark(i_thumb) },
  { key: "eye", topic: "Signs", label: "Seen", Icon: mark(i_eye) },
  { key: "verified", topic: "Tech", label: "Verified", Icon: mark(i_verified) },
  { key: "shield", topic: "Tech", label: "Shield", Icon: mark(i_shield) },
  { key: "fingerprint", topic: "Tech", label: "Identity", Icon: mark(i_fingerprint) },
  { key: "password", topic: "Tech", label: "Password", Icon: mark(i_password) },
  { key: "place", topic: "Travel", label: "Place", Icon: mark(i_place) },
  { key: "map", topic: "Travel", label: "Map", Icon: mark(i_map) },
  { key: "explore", topic: "Travel", label: "Explore", Icon: mark(i_explore) },
  { key: "train", topic: "Travel", label: "Train", Icon: mark(i_train) },
  { key: "bike", topic: "Travel", label: "Bike", Icon: mark(i_bike) },
  { key: "hotel", topic: "Travel", label: "Hotel", Icon: mark(i_hotel) },
  { key: "cafe", topic: "Life", label: "Cafe", Icon: mark(i_cafe) },
  { key: "drink", topic: "Life", label: "Drink", Icon: mark(i_drink) },
  { key: "cake", topic: "People", label: "Cake", Icon: mark(i_cake) },
  { key: "pizza", topic: "Life", label: "Pizza", Icon: mark(i_pizza) },
  { key: "spa", topic: "Life", label: "Calm", Icon: mark(i_spa) },
  { key: "soccer", topic: "Fun", label: "Sport", Icon: mark(i_soccer) },
  { key: "hiking", topic: "Travel", label: "Hiking", Icon: mark(i_hiking) },
  { key: "water", topic: "Nature", label: "Water", Icon: mark(i_water) },
  { key: "snow", topic: "Nature", label: "Snow", Icon: mark(i_snow) },
  { key: "storm", topic: "Nature", label: "Storm", Icon: mark(i_storm) },
  { key: "flower", topic: "Nature", label: "Flower", Icon: mark(i_flower) },
  { key: "handyman", topic: "Life", label: "Repair", Icon: mark(i_handyman) },
  { key: "hospital", topic: "Life", label: "Medical", Icon: mark(i_hospital) },
  { key: "pill", topic: "Life", label: "Medicine", Icon: mark(i_pill) },
  { key: "party", topic: "People", label: "Party", Icon: mark(i_party) },
  { key: "story", topic: "Fun", label: "Story", Icon: mark(i_story) },
  { key: "draw", topic: "Fun", label: "Draw", Icon: mark(i_draw) },
  { key: "edit", topic: "Work", label: "Edit", Icon: mark(i_edit) },
  { key: "translate", topic: "Work", label: "Language", Icon: mark(i_translate) },
  { key: "quote", topic: "Work", label: "Quote", Icon: mark(i_quote) },
  { key: "hash", topic: "Signs", label: "Hashtag", Icon: mark(i_hash) },
  { key: "category", topic: "Signs", label: "Category", Icon: mark(i_category) },
  { key: "layers", topic: "Tech", label: "Layers", Icon: mark(i_layers) },
  { key: "archive", topic: "Work", label: "Archive", Icon: mark(i_archive) },
  { key: "inbox", topic: "Work", label: "Inbox", Icon: mark(i_inbox) },
  { key: "download", topic: "Tech", label: "Download", Icon: mark(i_download) },
  { key: "upload", topic: "Tech", label: "Upload", Icon: mark(i_upload) },
  { key: "history", topic: "Tech", label: "History", Icon: mark(i_history) },
  { key: "recycle", topic: "Nature", label: "Recycle", Icon: mark(i_recycle) },
  { key: "legal", topic: "Work", label: "Legal", Icon: mark(i_legal) },
  { key: "handshake", topic: "People", label: "Deal", Icon: mark(i_handshake) },
  { key: "hub", topic: "Tech", label: "Hub", Icon: mark(i_hub) },
  { key: "tree", topic: "Tech", label: "Tree", Icon: mark(i_tree) },
  { key: "route", topic: "Travel", label: "Route", Icon: mark(i_route) },
  { key: "family", topic: "People", label: "Family", Icon: mark(i_family) },
  { key: "backpack", topic: "Travel", label: "Backpack", Icon: mark(i_backpack) },
  { key: "clothes", topic: "Life", label: "Clothes", Icon: mark(i_clothes) },
  { key: "watch", topic: "Life", label: "Watch", Icon: mark(i_watch) },
  { key: "casino", topic: "Fun", label: "Luck", Icon: mark(i_casino) },
  { key: "toys", topic: "Fun", label: "Toys", Icon: mark(i_toys) },
];
