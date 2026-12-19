Draw in the requested program. Do not import a substitute. Start with a new document unless the user selected an existing one. Check the active document, choose its tool, identify the canvas and confirm logical bounds. Request input devices and pin the active window after consent.

Use move 50% 50% --space window:@w1 or --space element:@3 only with trustworthy screen extents. Verify pointer hit where available. For strokes use mouse path, bezier, arc or ellipse. Angles start on the right, clockwise in degrees. Use --button left for a held stroke. Example batch command:
{"cmd":"mouse","kind":"arc","center":"500,480","radius":"155,125","from":20,"to":160,"button":"left","duration_ms":650}
Use a controlled script for multiple strokes. Check document changes, verify an authorized local preview if available, then close input-session. Never save over an existing document without authorization.
