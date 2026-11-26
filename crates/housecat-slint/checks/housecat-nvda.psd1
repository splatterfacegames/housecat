# What NVDA must say while housecat-slint is driven from the keyboard.
# Run with nvda-check.sh, which builds the four-segment scratch project these
# steps assume (all untranslated, Japanese source). ASCII only: the Japanese
# source text is not quoted here, so the row checks pin the number and status.
@{
    Steps = @(
        # The app starts with the focus on the grid, so go somewhere else first.
        @{ Name = 'the target editor is announced'; Press = 'ctrl+t'; Expect = 'Target text', 'edit' }
        @{ Name = 'the grid is announced'; Press = 'ctrl+g'; Expect = 'Segment grid' }
        @{ Name = 'the row arrived at is read with its status'; Press = 'down'; Expect = 'Segment 2', 'untranslated' }
        @{ Name = 'the next row is read'; Press = 'down'; Expect = 'Segment 3', 'untranslated' }
        @{ Name = 'moving back up reads that row'; Press = 'up'; Expect = 'Segment 2' }
        @{ Name = 'Enter moves to the target editor'; Press = 'enter'; Expect = 'Target text', 'edit' }
        @{ Name = 'a typed character is echoed'; Type = 'q'; Expect = 'q' }
        @{ Name = 'Esc returns to the grid'; Press = 'esc'; Expect = 'Segment grid' }
        @{ Name = 'confirming reads the row moved to'; Press = 'ctrl+enter'; Expect = 'Segment 3' }
        @{ Name = 'the confirmed row is read as reviewed'; Press = 'up'; Expect = 'Segment 2', 'reviewed' }
        @{ Name = 'the palette is announced as a dialog'; Press = 'ctrl+k'; Expect = 'Command palette', 'dialog' }
        @{ Name = 'typing in the palette is echoed'; Type = 'theme'; Expect = 'm' }
        @{ Name = 'the highlighted command is read'; Press = 'down'; Expect = 'Toggle theme' }
        @{ Name = 'Esc closes the palette'; Press = 'esc'; Absent = 'Command palette' }
        @{ Name = 'the palette opens again'; Press = 'ctrl+k'; Expect = 'Command palette' }
        @{ Name = 'a registry action is found by typing'; Type = 'aside'; Expect = 'e' }
        @{ Name = 'the registry action is read by its title'; Press = 'down'; Expect = 'Show segments set aside by reimport' }
        @{ Name = 'Enter runs it and the palette closes'; Press = 'enter'; Absent = 'Command palette' }
        @{ Name = 'a menu button is announced'; Focus = 'Segment'; Expect = 'Segment', 'button' }
        @{ Name = 'a menu opens on its first item, which is read'; Press = 'enter'; Expect = 'Confirm segment and go to the next' }
        @{ Name = 'Esc closes the menu'; Press = 'esc'; Expect = 'Segment', 'button' }
        # The cast's list dialog (cast.rs). The scratch scene has no speaker
        # tags, so the speakers list says so.
        # The empty list says why as the dialog opens (its announcement); Down
        # in an empty list moves nowhere, so says nothing new.
        @{ Name = 'the speakers dialog is announced, and its empty list says why'; Press = 'ctrl+g', 'ctrl+shift+s'; Expect = 'Speakers in this project', 'No line in this project has a speaker tag' }
        @{ Name = 'Esc closes the speakers dialog'; Press = 'esc'; Absent = 'Speakers in this project' }
        @{ Name = 'who speaks a line is a list, read entry by entry'; Press = 'ctrl+g', 'ctrl+shift+w'; Expect = 'Nobody' }
        @{ Name = 'Esc closes it'; Press = 'esc'; Absent = 'Who speaks line' }
        @{ Name = 'the Characters view is announced'; Press = 'ctrl+shift+c'; Expect = 'Character cards' }
        @{ Name = 'Esc returns to the grid from Characters'; Press = 'esc'; Expect = 'Segment grid' }
        # Story Lines view (X-01): opened by Ctrl+Shift+G; the scratch project has no kit imported.
        @{ Name = 'Ctrl+Shift+G announces Story Lines'; Press = 'ctrl+shift+g'; Expect = 'Story Lines', 'no Byron kit imported yet' }
        @{ Name = 'Esc returns to the grid from Story Lines'; Press = 'esc'; Expect = 'Segment grid' }
    )
}
