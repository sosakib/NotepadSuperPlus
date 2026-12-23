//! The small symbol for each family of files, from Lucide (ISC), on a 24 by 24 grid.

pub fn motif(family: &str) -> &'static str {
    match family {
        "Markdown" => {
            "<line x1='4' x2='20' y1='9' y2='9' /><line x1='4' x2='20' y1='15' y2='15' /><line x1='10' x2='8' y1='3' y2='21' /><line x1='16' x2='14' y1='3' y2='21' />"
        }
        "Text" => "<path d='M21 5H3' /><path d='M15 12H3' /><path d='M17 19H3' />",
        "Data" => {
            "<path d='M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2 2 2 0 0 1 2 2v5c0 1.1.9 2 2 2h1' /><path d='M16 21h1a2 2 0 0 0 2-2v-5c0-1.1.9-2 2-2a2 2 0 0 1-2-2V5a2 2 0 0 0-2-2h-1' />"
        }
        "Config" => {
            "<path d='M10 5H3' /><path d='M12 19H3' /><path d='M14 3v4' /><path d='M16 17v4' /><path d='M21 12h-9' /><path d='M21 19h-5' /><path d='M21 5h-7' /><path d='M8 10v4' /><path d='M8 12H3' />"
        }
        "Web" => {
            "<circle cx='12' cy='12' r='10' /><path d='M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20' /><path d='M2 12h20' />"
        }
        "Style" => {
            "<path d='M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z' /><circle cx='13.5' cy='6.5' r='.5' fill='currentColor' /><circle cx='17.5' cy='10.5' r='.5' fill='currentColor' /><circle cx='6.5' cy='12.5' r='.5' fill='currentColor' /><circle cx='8.5' cy='7.5' r='.5' fill='currentColor' />"
        }
        "Script" => "<path d='m18 16 4-4-4-4' /><path d='m6 8-4 4 4 4' /><path d='m14.5 4-5 16' />",
        "Typed script" => {
            "<path d='M15.536 11.293a1 1 0 0 0 0 1.414l2.376 2.377a1 1 0 0 0 1.414 0l2.377-2.377a1 1 0 0 0 0-1.414l-2.377-2.377a1 1 0 0 0-1.414 0z' /><path d='M2.297 11.293a1 1 0 0 0 0 1.414l2.377 2.377a1 1 0 0 0 1.414 0l2.377-2.377a1 1 0 0 0 0-1.414L6.088 8.916a1 1 0 0 0-1.414 0z' /><path d='M8.916 17.912a1 1 0 0 0 0 1.415l2.377 2.376a1 1 0 0 0 1.414 0l2.377-2.376a1 1 0 0 0 0-1.415l-2.377-2.376a1 1 0 0 0-1.414 0z' /><path d='M8.916 4.674a1 1 0 0 0 0 1.414l2.377 2.376a1 1 0 0 0 1.414 0l2.377-2.376a1 1 0 0 0 0-1.414l-2.377-2.377a1 1 0 0 0-1.414 0z' />"
        }
        "Systems" => {
            "<path d='M11 10.27 7 3.34' /><path d='m11 13.73-4 6.93' /><path d='M12 22v-2' /><path d='M12 2v2' /><path d='M14 12h8' /><path d='m17 20.66-1-1.73' /><path d='m17 3.34-1 1.73' /><path d='M2 12h2' /><path d='m20.66 17-1.73-1' /><path d='m20.66 7-1.73 1' /><path d='m3.34 17 1.73-1' /><path d='m3.34 7 1.73 1' /><circle cx='12' cy='12' r='2' /><circle cx='12' cy='12' r='8' />"
        }
        "Native" => {
            "<path d='M12 20v2' /><path d='M12 2v2' /><path d='M17 20v2' /><path d='M17 2v2' /><path d='M2 12h2' /><path d='M2 17h2' /><path d='M2 7h2' /><path d='M20 12h2' /><path d='M20 17h2' /><path d='M20 7h2' /><path d='M7 20v2' /><path d='M7 2v2' /><rect x='4' y='4' width='16' height='16' rx='2' /><rect x='8' y='8' width='8' height='8' rx='1' />"
        }
        "App" => {
            "<path d='M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z' /><path d='m3.3 7 8.7 5 8.7-5' /><path d='M12 22V12' />"
        }
        "Dynamic" => "<path d='m16 18 6-6-6-6' /><path d='m8 6-6 6 6 6' />",
        "Functional" => {
            "<path d='M18 7V5a1 1 0 0 0-1-1H6.5a.5.5 0 0 0-.4.8l4.5 6a2 2 0 0 1 0 2.4l-4.5 6a.5.5 0 0 0 .4.8H17a1 1 0 0 0 1-1v-2' />"
        }
        "Query" => {
            "<ellipse cx='12' cy='5' rx='9' ry='3' /><path d='M3 5v14a9 3 0 0 0 18 0V5' /><path d='M3 12a9 3 0 0 0 18 0' />"
        }
        "Shell" => "<path d='M12 19h8' /><path d='m4 17 6-6-6-6' />",
        _ => "",
    }
}
