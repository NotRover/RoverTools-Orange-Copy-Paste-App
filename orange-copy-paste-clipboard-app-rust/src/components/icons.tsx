import React from "react";
import { ICON_SIZES, materialIcon, type IconData, type IconProps, type IconSize } from "../materialIcon";
import accountCircleData from "@iconify-icons/material-symbols/account-circle-rounded";
import addData from "@iconify-icons/material-symbols/add-rounded";
import appsData from "@iconify-icons/material-symbols/apps-rounded";
import arrowDownwardData from "@iconify-icons/material-symbols/arrow-downward-rounded";
import arrowUpwardData from "@iconify-icons/material-symbols/arrow-upward-rounded";
import assignmentData from "@iconify-icons/material-symbols/assignment-rounded";
import attachFileData from "@iconify-icons/material-symbols/attach-file-rounded";
import barChartData from "@iconify-icons/material-symbols/bar-chart-rounded";
import blockData from "@iconify-icons/material-symbols/block-rounded";
import boltData from "@iconify-icons/material-symbols/bolt-rounded";
import campaignData from "@iconify-icons/material-symbols/campaign-rounded";
import cancelScheduleSendData from "@iconify-icons/material-symbols/cancel-schedule-send-rounded";
import chatData from "@iconify-icons/material-symbols/chat-rounded";
import checkData from "@iconify-icons/material-symbols/check-rounded";
import checklistData from "@iconify-icons/material-symbols/checklist-rounded";
import chevronRightData from "@iconify-icons/material-symbols/chevron-right-rounded";
import circleData from "@iconify-icons/material-symbols/circle-rounded";
import closeFullscreenData from "@iconify-icons/material-symbols/close-fullscreen-rounded";
import closeData from "@iconify-icons/material-symbols/close-rounded";
import cloudAlertData from "@iconify-icons/material-symbols/cloud-alert-rounded";
import cloudDoneData from "@iconify-icons/material-symbols/cloud-done-rounded";
import cloudOffData from "@iconify-icons/material-symbols/cloud-off-rounded";
import cloudData from "@iconify-icons/material-symbols/cloud-rounded";
import cloudUploadData from "@iconify-icons/material-symbols/cloud-upload-rounded";
import codeBlocksData from "@iconify-icons/material-symbols/code-blocks-rounded";
import codeData from "@iconify-icons/material-symbols/code-rounded";
import contentCopyData from "@iconify-icons/material-symbols/content-copy-rounded";
import contentPasteGoData from "@iconify-icons/material-symbols/content-paste-go-rounded";
import contentPasteOffData from "@iconify-icons/material-symbols/content-paste-off-rounded";
import cropSquareOutlineData from "@iconify-icons/material-symbols/crop-square-outline-rounded";
import crownData from "@iconify-icons/material-symbols/crown-rounded";
import darkModeData from "@iconify-icons/material-symbols/dark-mode-rounded";
import dashboardData from "@iconify-icons/material-symbols/dashboard-rounded";
import deleteData from "@iconify-icons/material-symbols/delete-rounded";
import descriptionData from "@iconify-icons/material-symbols/description-rounded";
import desktopWindowsData from "@iconify-icons/material-symbols/desktop-windows-rounded";
import dnsData from "@iconify-icons/material-symbols/dns-rounded";
import downloadData from "@iconify-icons/material-symbols/download-rounded";
import draftData from "@iconify-icons/material-symbols/draft-rounded";
import dragIndicatorData from "@iconify-icons/material-symbols/drag-indicator-rounded";
import editData from "@iconify-icons/material-symbols/edit-rounded";
import errorData from "@iconify-icons/material-symbols/error-rounded";
import fileCopyData from "@iconify-icons/material-symbols/file-copy-rounded";
import filterAltData from "@iconify-icons/material-symbols/filter-alt-rounded";
import filterNoneOutlineData from "@iconify-icons/material-symbols/filter-none-outline-rounded";
import folderOpenData from "@iconify-icons/material-symbols/folder-open-rounded";
import folderData from "@iconify-icons/material-symbols/folder-rounded";
import folderZipData from "@iconify-icons/material-symbols/folder-zip-rounded";
import formatAlignCenterData from "@iconify-icons/material-symbols/format-align-center-rounded";
import formatAlignLeftData from "@iconify-icons/material-symbols/format-align-left-rounded";
import formatAlignRightData from "@iconify-icons/material-symbols/format-align-right-rounded";
import formatBoldData from "@iconify-icons/material-symbols/format-bold-rounded";
import formatH1Data from "@iconify-icons/material-symbols/format-h1-rounded";
import formatH2Data from "@iconify-icons/material-symbols/format-h2-rounded";
import formatH3Data from "@iconify-icons/material-symbols/format-h3-rounded";
import formatItalicData from "@iconify-icons/material-symbols/format-italic-rounded";
import formatListBulletedData from "@iconify-icons/material-symbols/format-list-bulleted-rounded";
import formatListNumberedData from "@iconify-icons/material-symbols/format-list-numbered-rounded";
import formatQuoteData from "@iconify-icons/material-symbols/format-quote-rounded";
import formatStrikethroughData from "@iconify-icons/material-symbols/format-strikethrough-rounded";
import formatUnderlinedData from "@iconify-icons/material-symbols/format-underlined-rounded";
import gridViewData from "@iconify-icons/material-symbols/grid-view-rounded";
import groupAddData from "@iconify-icons/material-symbols/group-add-rounded";
import groupData from "@iconify-icons/material-symbols/group-rounded";
import groupsData from "@iconify-icons/material-symbols/groups-rounded";
import helpData from "@iconify-icons/material-symbols/help-rounded";
import historyData from "@iconify-icons/material-symbols/history-rounded";
import horizontalRuleData from "@iconify-icons/material-symbols/horizontal-rule-rounded";
import imageData from "@iconify-icons/material-symbols/image-rounded";
import infoData from "@iconify-icons/material-symbols/info-rounded";
import inkHighlighterData from "@iconify-icons/material-symbols/ink-highlighter-rounded";
import keyData from "@iconify-icons/material-symbols/key-rounded";
import keyboardArrowDownData from "@iconify-icons/material-symbols/keyboard-arrow-down-rounded";
import keyboardArrowUpData from "@iconify-icons/material-symbols/keyboard-arrow-up-rounded";
import keyboardData from "@iconify-icons/material-symbols/keyboard-rounded";
import labelImportantData from "@iconify-icons/material-symbols/label-important-rounded";
import layersData from "@iconify-icons/material-symbols/layers-rounded";
import lightModeData from "@iconify-icons/material-symbols/light-mode-rounded";
import linkData from "@iconify-icons/material-symbols/link-rounded";
import lockData from "@iconify-icons/material-symbols/lock-rounded";
import loginData from "@iconify-icons/material-symbols/login-rounded";
import logoutData from "@iconify-icons/material-symbols/logout-rounded";
import moreHorizData from "@iconify-icons/material-symbols/more-horiz-rounded";
import musicNoteData from "@iconify-icons/material-symbols/music-note-rounded";
import noteStackData from "@iconify-icons/material-symbols/note-stack-rounded";
import notesData from "@iconify-icons/material-symbols/notes-rounded";
import notificationsData from "@iconify-icons/material-symbols/notifications-rounded";
import openInFullData from "@iconify-icons/material-symbols/open-in-full-rounded";
import package2Data from "@iconify-icons/material-symbols/package-2-rounded";
import paletteData from "@iconify-icons/material-symbols/palette-rounded";
import personAddData from "@iconify-icons/material-symbols/person-add-rounded";
import personData from "@iconify-icons/material-symbols/person-rounded";
import playArrowData from "@iconify-icons/material-symbols/play-arrow-rounded";
import questionMarkData from "@iconify-icons/material-symbols/question-mark-rounded";
import refreshData from "@iconify-icons/material-symbols/refresh-rounded";
import removeData from "@iconify-icons/material-symbols/remove-rounded";
import scheduleData from "@iconify-icons/material-symbols/schedule-rounded";
import searchOffData from "@iconify-icons/material-symbols/search-off-rounded";
import searchData from "@iconify-icons/material-symbols/search-rounded";
import selectCheckBoxData from "@iconify-icons/material-symbols/select-check-box-rounded";
import sellData from "@iconify-icons/material-symbols/sell-rounded";
import sendData from "@iconify-icons/material-symbols/send-rounded";
import settingsData from "@iconify-icons/material-symbols/settings-rounded";
import shareData from "@iconify-icons/material-symbols/share-rounded";
import sortData from "@iconify-icons/material-symbols/sort-rounded";
import starOutlineData from "@iconify-icons/material-symbols/star-outline-rounded";
import starData from "@iconify-icons/material-symbols/star-rounded";
import tableData from "@iconify-icons/material-symbols/table-rounded";
import tableRowsData from "@iconify-icons/material-symbols/table-rows-rounded";
import tuneData from "@iconify-icons/material-symbols/tune-rounded";
import undoData from "@iconify-icons/material-symbols/undo-rounded";
import verifiedUserData from "@iconify-icons/material-symbols/verified-user-rounded";
import videocamData from "@iconify-icons/material-symbols/videocam-rounded";
import viewAgendaData from "@iconify-icons/material-symbols/view-agenda-rounded";
import viewColumn2Data from "@iconify-icons/material-symbols/view-column-2-rounded";
import viewSidebarOutlineData from "@iconify-icons/material-symbols/view-sidebar-outline-rounded";
import viewSidebarData from "@iconify-icons/material-symbols/view-sidebar-rounded";
import vitalSignsData from "@iconify-icons/material-symbols/vital-signs-rounded";
import warningData from "@iconify-icons/material-symbols/warning-rounded";
import zoomInData from "@iconify-icons/material-symbols/zoom-in-rounded";
import zoomOutData from "@iconify-icons/material-symbols/zoom-out-rounded";

/**
 * The icons of the app: Material Symbols, Rounded, filled. Entry cards and chips
 * have their own line icons in `cardIcons.tsx`. The marks a group
 * or label can choose from are in `lookIcons.tsx`, from the same set.
 *
 * Each is its own import, so a window bundles only the ones it shows. The sizes
 * are named in `materialIcon.tsx`. `true` marks an icon of bare lines, which is
 * drawn thicker when small.
 */

/* ── Actions ── */

export const TrashIcon = materialIcon(deleteData);
export const UndoIcon = materialIcon(undoData, "regular", true);
export const CheckIcon = materialIcon(checkData, "regular", true);
export const CloseIcon = materialIcon(closeData, "regular", true);
export const PlusIcon = materialIcon(addData, "regular", true);
export const EditIcon = materialIcon(editData);
export const CopyIcon = materialIcon(contentCopyData);
export const SearchIcon = materialIcon(searchData, "regular", true);
export const SearchXIcon = materialIcon(searchOffData);
export const FilterIcon = materialIcon(filterAltData);
export const DownloadIcon = materialIcon(downloadData, "regular", true);
export const RefreshIcon = materialIcon(refreshData, "regular", true);
export const SendIcon = materialIcon(sendData);
export const ShareIcon = materialIcon(shareData);
export const BlockIcon = materialIcon(blockData);
export const ExpandIcon = materialIcon(openInFullData, "regular", true);
export const CollapseIcon = materialIcon(closeFullscreenData, "regular", true);
export const MultiSelectIcon = materialIcon(selectCheckBoxData, "regular", true);
export const MoreIcon = materialIcon(moreHorizData);
export const GripIcon = materialIcon(dragIndicatorData);
export const ZoomInIcon = materialIcon(zoomInData);
export const ZoomOutIcon = materialIcon(zoomOutData);
export const LoginIcon = materialIcon(loginData, "regular", true);
export const LogoutIcon = materialIcon(logoutData, "regular", true);

/* ── Arrows ── */

export const ChevronDownIcon = materialIcon(keyboardArrowDownData, "small", true);
export const ChevronUpIcon = materialIcon(keyboardArrowUpData, "small", true);
export const ChevronRightIcon = materialIcon(chevronRightData, "small", true);
export const ArrowUpIcon = materialIcon(arrowUpwardData, "regular", true);
export const ArrowDownIcon = materialIcon(arrowDownwardData, "regular", true);

/* ── States and marks ── */

export const WarningIcon = materialIcon(warningData);
export const AlertIcon = materialIcon(errorData);
export const HelpIcon = materialIcon(helpData);
export const BellIcon = materialIcon(notificationsData);
export const KeyIcon = materialIcon(keyData);
export const LockIcon = materialIcon(lockData);
export const ShieldIcon = materialIcon(verifiedUserData);
export const CrownIcon = materialIcon(crownData);
export const DotIcon = materialIcon(circleData, "small");
export const InfoIcon = materialIcon(infoData);

/* ── Cloud ── */

export const CloudIcon = materialIcon(cloudData);
export const CloudDoneIcon = materialIcon(cloudDoneData);
export const CloudUploadIcon = materialIcon(cloudUploadData);
export const CloudOffIcon = materialIcon(cloudOffData);
export const CloudAlertIcon = materialIcon(cloudAlertData);

/* ── Things in the app ── */

export const ClipboardIcon = materialIcon(assignmentData);
export const ClipboardPasteIcon = materialIcon(contentPasteGoData);
export const TagIcon = materialIcon(sellData);
export const SystemLabelsIcon = materialIcon(labelImportantData);
export const KeyboardIcon = materialIcon(keyboardData);
export const BoltIcon = materialIcon(boltData);
export const GearIcon = materialIcon(settingsData);
export const TuneIcon = materialIcon(tuneData);
export const SunIcon = materialIcon(lightModeData);
export const MoonIcon = materialIcon(darkModeData);
export const AccountIcon = materialIcon(accountCircleData);
export const QuestionMarkIcon = materialIcon(questionMarkData);
export const PersonIcon = materialIcon(personData);
export const PeopleIcon = materialIcon(groupData);
export const GroupsIcon = materialIcon(groupsData);
export const AddPeopleIcon = materialIcon(groupAddData);
export const AddPersonIcon = materialIcon(personAddData);
export const DesktopIcon = materialIcon(desktopWindowsData);
export const ServerIcon = materialIcon(dnsData);
export const PackageIcon = materialIcon(package2Data);
export const LayersIcon = materialIcon(layersData);
export const BarChartIcon = materialIcon(barChartData);
export const ActivityIcon = materialIcon(vitalSignsData, "regular", true);
export const HistoryIcon = materialIcon(historyData, "regular", true);
export const MegaphoneIcon = materialIcon(campaignData);
export const ChatIcon = materialIcon(chatData);
export const ClockIcon = materialIcon(scheduleData);
export const SendCancelIcon = materialIcon(cancelScheduleSendData);
export const PasteOffIcon = materialIcon(contentPasteOffData);
export const CardStackIcon = materialIcon(noteStackData);

/** Material's `edit-document` with two lines of text cut into the page, which
 *  the set has no filled icon for. */
const notesPenData: IconData = {
  body: '<path fill="currentColor" fill-rule="evenodd" d="M6 22q-.825 0-1.412-.587T4 20V4q0-.825.588-1.412T6 2h7.175q.4 0 .763.15t.637.425l4.85 4.85q.275.275.425.638t.15.762V10.4q0 .275-.162.475t-.413.3q-.4.15-.763.388T18 12.1l-5.4 5.4q-.275.275-.437.638T12 18.9V21q0 .425-.288.713T11 22zm8-1v-1.65q0-.2.075-.387t.225-.338l5.225-5.2q.225-.225.5-.325t.55-.1q.3 0 .575.113t.5.337l.925.925q.2.225.313.5t.112.55t-.1.563t-.325.512l-5.2 5.2q-.15.15-.337.225T16.65 22H15q-.425 0-.712-.287T14 21m6.575-4.6l.925-.975l-.925-.925l-.95.95zM14 9h4l-5-5l5 5l-5-5v4q0 .425.288.713T14 9M8 10.5a1 1 0 0 0 0 2h6a1 1 0 0 0 0-2zM8 14.5a1 1 0 0 0 0 2h3a1 1 0 0 0 0-2z"/>',
};
export const NotesIcon = materialIcon(notesPenData);

/* ── Kinds of content ── */

export const TextLinesIcon = materialIcon(notesData, "regular", true);
export const LinkIcon = materialIcon(linkData, "regular", true);
export const CodeIcon = materialIcon(codeData, "regular", true);
export const ImageIcon = materialIcon(imageData);
export const VideoIcon = materialIcon(videocamData);
export const AudioIcon = materialIcon(musicNoteData);
export const DocumentIcon = materialIcon(descriptionData);
export const SheetIcon = materialIcon(tableData);
export const ArchiveIcon = materialIcon(folderZipData);
export const FileIcon = materialIcon(draftData);
export const FilesIcon = materialIcon(fileCopyData);
export const FolderIcon = materialIcon(folderData);
export const FolderOpenIcon = materialIcon(folderOpenData);
export const PaperclipIcon = materialIcon(attachFileData);

/* ── Playback ── */

export const PlayIcon = materialIcon(playArrowData, "small");

/* ── Layouts ── */

export const SquaresIcon = materialIcon(gridViewData);
export const DotGridIcon = materialIcon(appsData);
export const TilesIcon = materialIcon(dashboardData);
export const GridIcon = materialIcon(viewColumn2Data);
export const RowsIcon = materialIcon(tableRowsData);
export const SingleColumnIcon = materialIcon(viewAgendaData);

/* Sorting by name: `sort` runs from the longest line to the shortest, and the
   other direction is the same icon upside down. */
const sortFlippedData: IconData = {
  body: `<g transform="matrix(1 0 0 -1 0 24)">${sortData.body}</g>`,
};
export const SortAZIcon = materialIcon(sortFlippedData, "regular", true);
export const SortZAIcon = materialIcon(sortData, "regular", true);

/* ── Note editor ── */

export const BoldIcon = materialIcon(formatBoldData);
export const ItalicIcon = materialIcon(formatItalicData, "regular", true);
export const UnderlineIcon = materialIcon(formatUnderlinedData);
export const StrikethroughIcon = materialIcon(formatStrikethroughData);
export const CodeBlockIcon = materialIcon(codeBlocksData);
export const Heading1Icon = materialIcon(formatH1Data);
export const Heading2Icon = materialIcon(formatH2Data);
export const Heading3Icon = materialIcon(formatH3Data);
export const AlignLeftIcon = materialIcon(formatAlignLeftData, "regular", true);
export const AlignCenterIcon = materialIcon(formatAlignCenterData, "regular", true);
export const AlignRightIcon = materialIcon(formatAlignRightData, "regular", true);
export const QuoteIcon = materialIcon(formatQuoteData);
export const BulletListIcon = materialIcon(formatListBulletedData, "regular", true);
export const NumberedListIcon = materialIcon(formatListNumberedData);
export const ChecklistIcon = materialIcon(checklistData, "regular", true);
export const TableIcon = materialIcon(tableData);
export const DividerIcon = materialIcon(horizontalRuleData, "regular", true);
export const PaletteIcon = materialIcon(paletteData);
export const HighlighterIcon = materialIcon(inkHighlighterData);

/* ── Window buttons ── */

export const MinimizeIcon = materialIcon(removeData, 15, true);
export const MaximizeIcon = materialIcon(cropSquareOutlineData, 12);
export const RestoreIcon = materialIcon(filterNoneOutlineData, 11);
export const WindowCloseIcon = materialIcon(closeData, 16, true);

/* ── Icons with an on and an off look: filled, and outlined ── */

interface FillableIconProps extends IconProps {
  filled?: boolean;
}

/*#__NO_SIDE_EFFECTS__*/
function fillable(on: IconData, off: IconData): React.FC<FillableIconProps> {
  const On = materialIcon(on);
  const Off = materialIcon(off);
  return ({ filled = true, ...props }) => (filled ? <On {...props} /> : <Off {...props} />);
}

/** The same pin as on the cards. */
export { CardPinIcon as PinIcon } from "./cardIcons";
export const SaveStarIcon = fillable(starData, starOutlineData);
/** Filled while the side panel it opens is showing. */
export const SidePanelIcon = fillable(viewSidebarData, viewSidebarOutlineData);

/* ── Brand marks ──
 * Logos keep their own shapes and colours: Material Symbols has none. */

function brandSize(size: IconSize | "1em") {
  const px = size === "1em" ? size : ICON_SIZES[size];
  return { width: px, height: px };
}

/* ── Google "G" (brand colors) ── */

export const GoogleIcon: React.FC<IconProps> = ({ size = "large", className }) => (
  <svg {...brandSize(size)} viewBox="0 0 48 48" className={className} aria-hidden="true">
    <path fill="#EA4335" d="M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z" />
    <path fill="#4285F4" d="M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z" />
    <path fill="#FBBC05" d="M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z" />
    <path fill="#34A853" d="M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z" />
  </svg>
);

/* ── Operating systems (device list) ──
 * Flat logos in their own colours, so a row reads at a glance which kind of
 * machine it is. Each fills a 24-unit box edge to edge, so render them a size
 * or two smaller than the other icons. */

export const WindowsIcon: React.FC<IconProps> = ({ size = "large", className }) => (
  <svg {...brandSize(size)} viewBox="0 0 24 24" className={className} aria-hidden="true">
    <path
      fill="#0078D4"
      d="M2 2h9.3v9.3H2zM12.7 2H22v9.3h-9.3zM2 12.7h9.3V22H2zM12.7 12.7H22V22h-9.3z"
    />
  </svg>
);

export const AppleIcon: React.FC<IconProps> = ({ size = "large", className }) => (
  <svg {...brandSize(size)} viewBox="0 0 24 24" className={className} aria-hidden="true">
    <path
      fill="#A2AAAD"
      d="M12.152 6.896c-.948 0-2.415-1.078-3.96-1.04-2.04.027-3.91 1.183-4.961 3.014-2.117 3.675-.546 9.103 1.519 12.09 1.013 1.454 2.208 3.09 3.792 3.039 1.52-.065 2.09-.987 3.935-.987 1.831 0 2.35.987 3.96.948 1.637-.026 2.676-1.48 3.676-2.948 1.156-1.688 1.636-3.325 1.662-3.415-.039-.013-3.182-1.221-3.22-4.857-.026-3.04 2.48-4.494 2.597-4.559-1.429-2.09-3.623-2.324-4.39-2.376-2-.156-3.675 1.09-4.61 1.09zM15.53 3.83c.843-1.012 1.4-2.427 1.245-3.83-1.207.052-2.662.805-3.532 1.818-.78.896-1.454 2.338-1.273 3.714 1.338.104 2.715-.688 3.559-1.701"
    />
  </svg>
);

export const AndroidIcon: React.FC<IconProps> = ({ size = "large", className }) => (
  <svg {...brandSize(size)} viewBox="0 0 24 24" className={className} aria-hidden="true">
    <path
      fill="#3DDC84"
      d="M17.523 15.341a1 1 0 1 1 0-2 1 1 0 0 1 0 2m-11.046 0a1 1 0 1 1 0-2 1 1 0 0 1 0 2m11.405-6.02 1.997-3.459a.416.416 0 0 0-.72-.416l-2.022 3.503C15.59 8.244 13.853 7.851 12 7.851s-3.59.393-5.137 1.099L4.841 5.447a.416.416 0 0 0-.72.415l1.997 3.46C2.689 11.187.343 14.659 0 18.761h24c-.344-4.102-2.689-7.574-6.118-9.44"
    />
  </svg>
);

/* Tux, from Simple Icons (CC0). One silhouette, so one flat colour: the same
 * silver as the Apple mark, which holds up on both themes where a black body
 * would sink into the dark one. */
export const LinuxIcon: React.FC<IconProps> = ({ size = "large", className }) => (
  <svg {...brandSize(size)} viewBox="0 0 24 24" className={className} aria-hidden="true">
    <path
      fill="#A2AAAD"
      d="M12.504 0c-.155 0-.315.008-.48.021-4.226.333-3.105 4.807-3.17 6.298-.076 1.092-.3 1.953-1.05 3.02-.885 1.051-2.127 2.75-2.716 4.521-.278.832-.41 1.684-.287 2.489a.424.424 0 00-.11.135c-.26.268-.45.6-.663.839-.199.199-.485.267-.797.4-.313.136-.658.269-.864.68-.09.189-.136.394-.132.602 0 .199.027.4.055.536.058.399.116.728.04.97-.249.68-.28 1.145-.106 1.484.174.334.535.47.94.601.81.2 1.91.135 2.774.6.926.466 1.866.67 2.616.47.526-.116.97-.464 1.208-.946.587-.003 1.23-.269 2.26-.334.699-.058 1.574.267 2.577.2.025.134.063.198.114.333l.003.003c.391.778 1.113 1.132 1.884 1.071.771-.06 1.592-.536 2.257-1.306.631-.765 1.683-1.084 2.378-1.503.348-.199.629-.469.649-.853.023-.4-.2-.811-.714-1.376v-.097l-.003-.003c-.17-.2-.25-.535-.338-.926-.085-.401-.182-.786-.492-1.046h-.003c-.059-.054-.123-.067-.188-.135a.357.357 0 00-.19-.064c.431-1.278.264-2.55-.173-3.694-.533-1.41-1.465-2.638-2.175-3.483-.796-1.005-1.576-1.957-1.56-3.368.026-2.152.236-6.133-3.544-6.139zm.529 3.405h.013c.213 0 .396.062.584.198.19.135.33.332.438.533.105.259.158.459.166.724 0-.02.006-.04.006-.06v.105a.086.086 0 01-.004-.021l-.004-.024a1.807 1.807 0 01-.15.706.953.953 0 01-.213.335.71.71 0 00-.088-.042c-.104-.045-.198-.064-.284-.133a1.312 1.312 0 00-.22-.066c.05-.06.146-.133.183-.198.053-.128.082-.264.088-.402v-.02a1.21 1.21 0 00-.061-.4c-.045-.134-.101-.2-.183-.333-.084-.066-.167-.132-.267-.132h-.016c-.093 0-.176.03-.262.132a.8.8 0 00-.205.334 1.18 1.18 0 00-.09.4v.019c.002.089.008.179.02.267-.193-.067-.438-.135-.607-.202a1.635 1.635 0 01-.018-.2v-.02a1.772 1.772 0 01.15-.768c.082-.22.232-.406.43-.533a.985.985 0 01.594-.2zm-2.962.059h.036c.142 0 .27.048.399.135.146.129.264.288.344.465.09.199.14.4.153.667v.004c.007.134.006.2-.002.266v.08c-.03.007-.056.018-.083.024-.152.055-.274.135-.393.2.012-.09.013-.18.003-.267v-.015c-.012-.133-.04-.2-.082-.333a.613.613 0 00-.166-.267.248.248 0 00-.183-.064h-.021c-.071.006-.13.04-.186.132a.552.552 0 00-.12.27.944.944 0 00-.023.33v.015c.012.135.037.2.08.334.046.134.098.2.166.268.01.009.02.018.034.024-.07.057-.117.07-.176.136a.304.304 0 01-.131.068 2.62 2.62 0 01-.275-.402 1.772 1.772 0 01-.155-.667 1.759 1.759 0 01.08-.668 1.43 1.43 0 01.283-.535c.128-.133.26-.2.418-.2zm1.37 1.706c.332 0 .733.065 1.216.399.293.2.523.269 1.052.468h.003c.255.136.405.266.478.399v-.131a.571.571 0 01.016.47c-.123.31-.516.643-1.063.842v.002c-.268.135-.501.333-.775.465-.276.135-.588.292-1.012.267a1.139 1.139 0 01-.448-.067 3.566 3.566 0 01-.322-.198c-.195-.135-.363-.332-.612-.465v-.005h-.005c-.4-.246-.616-.512-.686-.71-.07-.268-.005-.47.193-.6.224-.135.38-.271.483-.336.104-.074.143-.102.176-.131h.002v-.003c.169-.202.436-.47.839-.601.139-.036.294-.065.466-.065zm2.8 2.142c.358 1.417 1.196 3.475 1.735 4.473.286.534.855 1.659 1.102 3.024.156-.005.33.018.513.064.646-1.671-.546-3.467-1.089-3.966-.22-.2-.232-.335-.123-.335.59.534 1.365 1.572 1.646 2.757.13.535.16 1.104.021 1.67.067.028.135.06.205.067 1.032.534 1.413.938 1.23 1.537v-.043c-.06-.003-.12 0-.18 0h-.016c.151-.467-.182-.825-1.065-1.224-.915-.4-1.646-.336-1.77.465-.008.043-.013.066-.018.135-.068.023-.139.053-.209.064-.43.268-.662.669-.793 1.187-.13.533-.17 1.156-.205 1.869v.003c-.02.334-.17.838-.319 1.35-1.5 1.072-3.58 1.538-5.348.334a2.645 2.645 0 00-.402-.533 1.45 1.45 0 00-.275-.333c.182 0 .338-.03.465-.067a.615.615 0 00.314-.334c.108-.267 0-.697-.345-1.163-.345-.467-.931-.995-1.788-1.521-.63-.4-.986-.87-1.15-1.396-.165-.534-.143-1.085-.015-1.645.245-1.07.873-2.11 1.274-2.763.107-.065.037.135-.408.974-.396.751-1.14 2.497-.122 3.854a8.123 8.123 0 01.647-2.876c.564-1.278 1.743-3.504 1.836-5.268.048.036.217.135.289.202.218.133.38.333.59.465.21.201.477.335.876.335.039.003.075.006.11.006.412 0 .73-.134.997-.268.29-.134.52-.334.74-.4h.005c.467-.135.835-.402 1.044-.7zm2.185 8.958c.037.6.343 1.245.882 1.377.588.134 1.434-.333 1.791-.765l.211-.01c.315-.007.577.01.847.268l.003.003c.208.199.305.53.391.876.085.4.154.78.409 1.066.486.527.645.906.636 1.14l.003-.007v.018l-.003-.012c-.015.262-.185.396-.498.595-.63.401-1.746.712-2.457 1.57-.618.737-1.37 1.14-2.036 1.191-.664.053-1.237-.2-1.574-.898l-.005-.003c-.21-.4-.12-1.025.056-1.69.176-.668.428-1.344.463-1.897.037-.714.076-1.335.195-1.814.12-.465.308-.797.641-.984l.045-.022zm-10.814.049h.01c.053 0 .105.005.157.014.376.055.706.333 1.023.752l.91 1.664.003.003c.243.533.754 1.064 1.189 1.637.434.598.77 1.131.729 1.57v.006c-.057.744-.48 1.148-1.125 1.294-.645.135-1.52.002-2.395-.464-.968-.536-2.118-.469-2.857-.602-.369-.066-.61-.2-.723-.4-.11-.2-.113-.602.123-1.23v-.004l.002-.003c.117-.334.03-.752-.027-1.118-.055-.401-.083-.71.043-.94.16-.334.396-.4.69-.533.294-.135.64-.202.915-.47h.002v-.002c.256-.268.445-.601.668-.838.19-.201.38-.336.663-.336zm7.159-9.074c-.435.201-.945.535-1.488.535-.542 0-.97-.267-1.28-.466-.154-.134-.28-.268-.373-.335-.164-.134-.144-.333-.074-.333.109.016.129.134.199.2.096.066.215.2.36.333.292.2.68.467 1.167.467.485 0 1.053-.267 1.398-.466.195-.135.445-.334.648-.467.156-.136.149-.267.279-.267.128.016.034.134-.147.332a8.097 8.097 0 01-.69.468zm-1.082-1.583V5.64c-.006-.02.013-.042.029-.05.074-.043.18-.027.26.004.063 0 .16.067.15.135-.006.049-.085.066-.135.066-.055 0-.092-.043-.141-.068-.052-.018-.146-.008-.163-.065zm-.551 0c-.02.058-.113.049-.166.066-.047.025-.086.068-.14.068-.05 0-.13-.02-.136-.068-.01-.066.088-.133.15-.133.08-.031.184-.047.259-.005.019.009.036.03.03.05v.02h.003z"
    />
  </svg>
);
