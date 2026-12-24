import React from "react";
import { Icon, type IconifyIcon } from "@iconify/react";
import i_rocket from "@iconify-icons/material-symbols/rocket-launch-rounded";
import i_work from "@iconify-icons/material-symbols/work-rounded";
import i_home from "@iconify-icons/material-symbols/home-rounded";
import i_groups from "@iconify-icons/material-symbols/groups-rounded";
import i_school from "@iconify-icons/material-symbols/school-rounded";
import i_code from "@iconify-icons/material-symbols/code-rounded";
import i_idea from "@iconify-icons/material-symbols/lightbulb-rounded";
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
import i_pin from "@iconify-icons/material-symbols/keep-rounded";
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

type GlyphProps = {
  size?: number | string;
  color?: string;
  className?: string;
  style?: React.CSSProperties;
};

/** Wraps icon data as a component sized by `size`, 1em (the font size) by default. */
function glyph(data: IconifyIcon): React.FC<GlyphProps> {
  const Glyph: React.FC<GlyphProps> = ({ size = "1em", color, className, style }) => (
    <Icon icon={data} width={size} height={size} color={color} className={className} style={style} aria-hidden />
  );
  return Glyph;
}

export const LOOK_ICONS: { key: string; label: string; Icon: React.FC<GlyphProps> }[] = [
  { key: "rocket", label: "Rocket", Icon: glyph(i_rocket) },
  { key: "work", label: "Work", Icon: glyph(i_work) },
  { key: "home", label: "Home", Icon: glyph(i_home) },
  { key: "groups", label: "People", Icon: glyph(i_groups) },
  { key: "school", label: "School", Icon: glyph(i_school) },
  { key: "code", label: "Code", Icon: glyph(i_code) },
  { key: "idea", label: "Idea", Icon: glyph(i_idea) },
  { key: "bolt", label: "Bolt", Icon: glyph(i_bolt) },
  { key: "star", label: "Star", Icon: glyph(i_star) },
  { key: "heart", label: "Heart", Icon: glyph(i_heart) },
  { key: "sparkle", label: "Sparkle", Icon: glyph(i_sparkle) },
  { key: "bookmark", label: "Bookmark", Icon: glyph(i_bookmark) },
  { key: "coffee", label: "Coffee", Icon: glyph(i_coffee) },
  { key: "food", label: "Food", Icon: glyph(i_food) },
  { key: "shopping", label: "Shopping", Icon: glyph(i_shopping) },
  { key: "fitness", label: "Fitness", Icon: glyph(i_fitness) },
  { key: "games", label: "Games", Icon: glyph(i_games) },
  { key: "music", label: "Music", Icon: glyph(i_music) },
  { key: "camera", label: "Camera", Icon: glyph(i_camera) },
  { key: "palette", label: "Art", Icon: glyph(i_palette) },
  { key: "flight", label: "Travel", Icon: glyph(i_flight) },
  { key: "eco", label: "Leaf", Icon: glyph(i_eco) },
  { key: "forest", label: "Forest", Icon: glyph(i_forest) },
  { key: "pets", label: "Pets", Icon: glyph(i_pets) },
  { key: "fire", label: "Fire", Icon: glyph(i_fire) },
  { key: "diamond", label: "Diamond", Icon: glyph(i_diamond) },
  { key: "chat", label: "Chat", Icon: glyph(i_chat) },
  { key: "mail", label: "Mail", Icon: glyph(i_mail) },
  { key: "calendar", label: "Calendar", Icon: glyph(i_calendar) },
  { key: "book", label: "Book", Icon: glyph(i_book) },
  { key: "terminal", label: "Terminal", Icon: glyph(i_terminal) },
  { key: "science", label: "Science", Icon: glyph(i_science) },
  { key: "brush", label: "Design", Icon: glyph(i_brush) },
  { key: "puzzle", label: "Puzzle", Icon: glyph(i_puzzle) },
  { key: "lock", label: "Lock", Icon: glyph(i_lock) },
  { key: "key", label: "Key", Icon: glyph(i_key) },
  { key: "cloud", label: "Cloud", Icon: glyph(i_cloud) },
  { key: "globe", label: "Globe", Icon: glyph(i_globe) },
  { key: "flag", label: "Flag", Icon: glyph(i_flag) },
  { key: "trophy", label: "Trophy", Icon: glyph(i_trophy) },
  { key: "gift", label: "Gift", Icon: glyph(i_gift) },
  { key: "savings", label: "Savings", Icon: glyph(i_savings) },
  { key: "store", label: "Store", Icon: glyph(i_store) },
  { key: "box", label: "Box", Icon: glyph(i_box) },
  { key: "health", label: "Health", Icon: glyph(i_health) },
  { key: "baby", label: "Family", Icon: glyph(i_baby) },
  { key: "car", label: "Car", Icon: glyph(i_car) },
  { key: "beach", label: "Beach", Icon: glyph(i_beach) },
  { key: "anchor", label: "Anchor", Icon: glyph(i_anchor) },
  { key: "sun", label: "Sun", Icon: glyph(i_sun) },
  { key: "moon", label: "Moon", Icon: glyph(i_moon) },
  { key: "movie", label: "Movies", Icon: glyph(i_movie) },
  { key: "tag", label: "Tag", Icon: glyph(i_tag) },
  { key: "link", label: "Link", Icon: glyph(i_link) },
  { key: "image", label: "Image", Icon: glyph(i_image) },
  { key: "video", label: "Video", Icon: glyph(i_video) },
  { key: "mic", label: "Voice", Icon: glyph(i_mic) },
  { key: "headphones", label: "Audio", Icon: glyph(i_headphones) },
  { key: "doc", label: "Document", Icon: glyph(i_doc) },
  { key: "article", label: "Article", Icon: glyph(i_article) },
  { key: "folder", label: "Folder", Icon: glyph(i_folder) },
  { key: "note", label: "Note", Icon: glyph(i_note) },
  { key: "paste", label: "Clipboard", Icon: glyph(i_paste) },
  { key: "checklist", label: "Checklist", Icon: glyph(i_checklist) },
  { key: "done", label: "Done", Icon: glyph(i_done) },
  { key: "pin", label: "Pin", Icon: glyph(i_pin) },
  { key: "clock", label: "Time", Icon: glyph(i_clock) },
  { key: "alarm", label: "Alarm", Icon: glyph(i_alarm) },
  { key: "event", label: "Event", Icon: glyph(i_event) },
  { key: "timer", label: "Timer", Icon: glyph(i_timer) },
  { key: "bell", label: "Reminder", Icon: glyph(i_bell) },
  { key: "warning", label: "Warning", Icon: glyph(i_warning) },
  { key: "info", label: "Info", Icon: glyph(i_info) },
  { key: "question", label: "Question", Icon: glyph(i_question) },
  { key: "bug", label: "Bug", Icon: glyph(i_bug) },
  { key: "build", label: "Tools", Icon: glyph(i_build) },
  { key: "settings", label: "Settings", Icon: glyph(i_settings) },
  { key: "data", label: "Data", Icon: glyph(i_data) },
  { key: "database", label: "Database", Icon: glyph(i_database) },
  { key: "server", label: "Server", Icon: glyph(i_server) },
  { key: "api", label: "API", Icon: glyph(i_api) },
  { key: "wifi", label: "Network", Icon: glyph(i_wifi) },
  { key: "phone", label: "Phone", Icon: glyph(i_phone) },
  { key: "laptop", label: "Laptop", Icon: glyph(i_laptop) },
  { key: "desktop", label: "Desktop", Icon: glyph(i_desktop) },
  { key: "keyboard", label: "Keyboard", Icon: glyph(i_keyboard) },
  { key: "qr", label: "QR code", Icon: glyph(i_qr) },
  { key: "robot", label: "AI", Icon: glyph(i_robot) },
  { key: "brain", label: "Thinking", Icon: glyph(i_brain) },
  { key: "cart", label: "Cart", Icon: glyph(i_cart) },
  { key: "money", label: "Money", Icon: glyph(i_money) },
  { key: "receipt", label: "Receipt", Icon: glyph(i_receipt) },
  { key: "card", label: "Card", Icon: glyph(i_card) },
  { key: "bank", label: "Bank", Icon: glyph(i_bank) },
  { key: "trend", label: "Growth", Icon: glyph(i_trend) },
  { key: "chart", label: "Chart", Icon: glyph(i_chart) },
  { key: "forum", label: "Discussion", Icon: glyph(i_forum) },
  { key: "send", label: "Send", Icon: glyph(i_send) },
  { key: "contact", label: "Contact", Icon: glyph(i_contact) },
  { key: "person", label: "Person", Icon: glyph(i_person) },
  { key: "thumb", label: "Like", Icon: glyph(i_thumb) },
  { key: "eye", label: "Seen", Icon: glyph(i_eye) },
  { key: "verified", label: "Verified", Icon: glyph(i_verified) },
  { key: "shield", label: "Shield", Icon: glyph(i_shield) },
  { key: "fingerprint", label: "Identity", Icon: glyph(i_fingerprint) },
  { key: "password", label: "Password", Icon: glyph(i_password) },
  { key: "place", label: "Place", Icon: glyph(i_place) },
  { key: "map", label: "Map", Icon: glyph(i_map) },
  { key: "explore", label: "Explore", Icon: glyph(i_explore) },
  { key: "train", label: "Train", Icon: glyph(i_train) },
  { key: "bike", label: "Bike", Icon: glyph(i_bike) },
  { key: "hotel", label: "Hotel", Icon: glyph(i_hotel) },
  { key: "cafe", label: "Cafe", Icon: glyph(i_cafe) },
  { key: "drink", label: "Drink", Icon: glyph(i_drink) },
  { key: "cake", label: "Cake", Icon: glyph(i_cake) },
  { key: "pizza", label: "Pizza", Icon: glyph(i_pizza) },
  { key: "spa", label: "Calm", Icon: glyph(i_spa) },
  { key: "soccer", label: "Sport", Icon: glyph(i_soccer) },
  { key: "hiking", label: "Hiking", Icon: glyph(i_hiking) },
  { key: "water", label: "Water", Icon: glyph(i_water) },
  { key: "snow", label: "Snow", Icon: glyph(i_snow) },
  { key: "storm", label: "Storm", Icon: glyph(i_storm) },
  { key: "flower", label: "Flower", Icon: glyph(i_flower) },
  { key: "handyman", label: "Repair", Icon: glyph(i_handyman) },
  { key: "hospital", label: "Medical", Icon: glyph(i_hospital) },
  { key: "pill", label: "Medicine", Icon: glyph(i_pill) },
  { key: "party", label: "Party", Icon: glyph(i_party) },
  { key: "story", label: "Story", Icon: glyph(i_story) },
  { key: "draw", label: "Draw", Icon: glyph(i_draw) },
  { key: "edit", label: "Edit", Icon: glyph(i_edit) },
  { key: "translate", label: "Language", Icon: glyph(i_translate) },
  { key: "quote", label: "Quote", Icon: glyph(i_quote) },
  { key: "hash", label: "Hashtag", Icon: glyph(i_hash) },
  { key: "category", label: "Category", Icon: glyph(i_category) },
  { key: "layers", label: "Layers", Icon: glyph(i_layers) },
  { key: "archive", label: "Archive", Icon: glyph(i_archive) },
  { key: "inbox", label: "Inbox", Icon: glyph(i_inbox) },
  { key: "download", label: "Download", Icon: glyph(i_download) },
  { key: "upload", label: "Upload", Icon: glyph(i_upload) },
  { key: "history", label: "History", Icon: glyph(i_history) },
  { key: "recycle", label: "Recycle", Icon: glyph(i_recycle) },
  { key: "legal", label: "Legal", Icon: glyph(i_legal) },
  { key: "handshake", label: "Deal", Icon: glyph(i_handshake) },
  { key: "hub", label: "Hub", Icon: glyph(i_hub) },
  { key: "tree", label: "Tree", Icon: glyph(i_tree) },
  { key: "route", label: "Route", Icon: glyph(i_route) },
  { key: "family", label: "Family", Icon: glyph(i_family) },
  { key: "backpack", label: "Backpack", Icon: glyph(i_backpack) },
  { key: "clothes", label: "Clothes", Icon: glyph(i_clothes) },
  { key: "watch", label: "Watch", Icon: glyph(i_watch) },
  { key: "casino", label: "Luck", Icon: glyph(i_casino) },
  { key: "toys", label: "Toys", Icon: glyph(i_toys) },
];
