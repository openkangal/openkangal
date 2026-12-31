// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moulded and machined plastics of the built-in library
//! (docs/design/material-data.md). They creep, and their values change with
//! heat and moisture, so none of these says anything about a load that stays
//! or a warm part.

use super::grade::{grade, Grade};
use crate::material::{Family, Material};
use crate::slot::Slot;

const UNFILLED: &str = "Plastics, unfilled";
const FILLED: &str = "Plastics, glass fibre";
const PA6: &str = "Ensinger, data sheet of TECAMID 6";
const PA6_MOIST: &str = "BASF, preliminary data sheet of Ultramid B3S HP R01, conditioned values";
const PA66: &str = "Mitsubishi Chemical Advanced Materials, data sheet of Ertalon 66 SA";
const PET: &str = "Mitsubishi Chemical Advanced Materials, data sheet of Ertalyte PET-P";
const PEEK: &str = "Ensinger, data sheet of TECAPEEK";
const PTFE: &str = "Ensinger, data sheet of TECAFLON PTFE";
const POM: &str = "R\u{f6}chling, data sheet of Sustarin C";
const PC: &str = "Covestro, data sheet of Makrolon 2405";
const ABS: &str = "BASF, data sheet of Terluran GP-22";
const PP: &str = "R\u{f6}chling, data sheet of Polystone P homopolymer";
const PE: &str = "R\u{f6}chling, data sheet of Polystone D, PE 500";
const PVC: &str = "R\u{f6}chling, data sheet of Trovidur PVC-U";
const PMMA: &str = "Evonik, technical information 211-1 of Plexiglas GS and XT, table";
const PA66_GF30: &str = "BASF, data sheet of Ultramid A3EG6 EQ";
const LEAST: &str = "Smallest value of the maker";
/// Of the strength in compression of these sheets.
const SQUEEZED: &str = "Stress at a compression of 5 %";

pub(super) fn materials() -> Vec<Material> {
    let all = [
        abs(),
        pa6(),
        pa6_moist(),
        pa66(),
        pc(),
        pom(),
        pet(),
        peek(),
        ptfe(),
        pp(),
        pc_abs(),
        pe_hd(),
        pvc(),
        pmma(),
        ps(),
        pa66_gf30(),
        pp_gf30(),
    ];
    all.map(Grade::done).into()
}

fn plastic(name: &str, color: [u8; 3]) -> Grade {
    grade(Family::Plastic, UNFILLED, name, color)
}

fn abs() -> Grade {
    plastic("ABS", [232, 226, 210])
        .about("Moulded; tough, easy to paint and glue")
        .from(ABS)
        .density(1040.0)
        .young(2300.0)
        .usual_poisson(0.35)
        .expansion(95.0)
        .note("Given as 80 to 110")
        .conductivity(0.17)
        .yields(45.0)
        .put(Slot::ServiceTemperature, 80.0)
        .note("For a short time")
        .unchecked()
        .heat_capacity(1400.0)
}

fn pa6() -> Grade {
    plastic("PA6", [236, 232, 220])
        .about("Dry, as moulded or machined. In the air of a room it takes up about 3 % of water and gets about three times softer: then choose PA6, conditioned")
        .also("polyamide 6, nylon 6")
        .from(PA6)
        .density(1140.0)
        .young(3300.0)
        .usual_poisson(0.39)
        .expansion(120.0)
        .conductivity(0.37)
        .heat_capacity(1600.0)
        .yields(78.0)
        .tensile(79.0)
        .compressive(86.0)
        .note(SQUEEZED)
        .put(Slot::ServiceTemperature, 100.0)
        .put(Slot::MeltingTemperature, 221.0)
        .put(Slot::HardnessShoreD, 79.0)
}

fn pa6_moist() -> Grade {
    plastic("PA6, conditioned", [232, 228, 212])
        .about("In balance with air of 50 % humidity at 23 \u{b0}C, about 3 % of water; tougher, much softer and weaker than dry")
        .from(PA6_MOIST)
        .young(1000.0)
        .note("The same grade dry: 3200")
        .usual_poisson(0.42)
        .yields(40.0)
        .note("Typical value, not guaranteed; the same grade dry: 80")
        .put(Slot::MeltingTemperature, 220.0)
        .unchecked()
        .density(1140.0)
        .expansion(100.0)
        .conductivity(0.35)
        .heat_capacity(1700.0)
}

fn pa66() -> Grade {
    plastic("PA66", [234, 228, 214])
        .about("Dry; stiffer and more heat resistant than PA6. Moisture lowers the stiffness to about a third")
        .also("polyamide 66, nylon 6/6")
        .from(PA66)
        .density(1140.0)
        .young(3240.0)
        .note("In bending")
        .usual_poisson(0.39)
        .expansion([(20.0, 80.0), (60.0, 80.0), (100.0, 95.0)])
        .conductivity(0.28)
        .yields(90.0)
        .note("Highest stress of the tensile test")
        .compressive(100.0)
        .note(SQUEEZED)
        .put(Slot::HardnessShoreD, 88.0)
        .unchecked()
        .heat_capacity(1700.0)
        .put(Slot::MeltingTemperature, 260.0)
}

fn pc() -> Grade {
    plastic("PC", [220, 226, 232])
        .about("Clear and very tough; sensitive to solvents and notches")
        .also("polycarbonate")
        .from(PC)
        .density(1200.0)
        .young(2400.0)
        .note("After 1000 h under load 1900")
        .usual_poisson(0.37)
        .expansion(65.0)
        .conductivity(0.2)
        .yields(65.0)
        .unchecked()
        .heat_capacity(1200.0)
        .put(Slot::ServiceTemperature, 115.0)
}

fn pom() -> Grade {
    plastic("POM", [246, 246, 240])
        .about("Copolymer for gears and sliding parts")
        .also("POM-C, acetal")
        .from(POM)
        .density(1410.0)
        .young(2800.0)
        .usual_poisson(0.35)
        .expansion(110.0)
        .conductivity(0.31)
        .heat_capacity(1500.0)
        .yields(67.0)
        .put(Slot::ServiceTemperature, 100.0)
        .put(Slot::MeltingTemperature, 165.0)
        .put(Slot::HardnessShoreD, 81.0)
}

fn pet() -> Grade {
    plastic("PET", [242, 242, 238])
        .about("Partly crystalline; keeps its size, for sliding parts")
        .also("PET-P")
        .from(PET)
        .density(1390.0)
        .young(3500.0)
        .usual_poisson(0.38)
        .expansion([(20.0, 60.0), (60.0, 60.0), (100.0, 80.0)])
        .conductivity(0.29)
        .yields(90.0)
        .note("Highest stress of the tensile test")
        .compressive(107.0)
        .note(SQUEEZED)
        .put(Slot::ServiceTemperature, 100.0)
        .put(Slot::MeltingTemperature, 245.0)
        .put(Slot::HardnessShoreD, 84.0)
        .unchecked()
        .heat_capacity(1100.0)
}

fn peek() -> Grade {
    plastic("PEEK", [200, 182, 142])
        .about("Unfilled; for heat and chemicals")
        .from(PEEK)
        .density(1310.0)
        .young(4200.0)
        .usual_poisson(0.4)
        .expansion(50.0)
        .conductivity(0.27)
        .heat_capacity(1100.0)
        .yields(116.0)
        .note("The tensile strength is the same")
        .compressive(102.0)
        .note(SQUEEZED)
        .put(Slot::ServiceTemperature, 260.0)
        .put(Slot::MeltingTemperature, 341.0)
        .put(Slot::HardnessShoreD, 89.0)
}

fn ptfe() -> Grade {
    plastic("PTFE", [248, 248, 246])
        .about("Slides best and resists nearly everything; creeps under small loads")
        .from(PTFE)
        .density(2150.0)
        .expansion(130.0)
        .conductivity(0.2)
        .tensile(22.0)
        .put(Slot::ServiceTemperature, 260.0)
        .put(Slot::HardnessShoreD, 55.0)
        .unchecked()
        .young(500.0)
        .poisson(0.46)
        .heat_capacity(1000.0)
        .yields(10.0)
}

fn pp() -> Grade {
    plastic("PP", [236, 236, 228])
        .about("Homopolymer; for living hinges and containers")
        .from(PP)
        .density(905.0)
        .note("The maker says over 900")
        .young(1500.0)
        .note(LEAST)
        .usual_poisson(0.42)
        .expansion(155.0)
        .note("Middle of 120 to 190")
        .conductivity(0.2)
        .heat_capacity(1700.0)
        .yields(30.0)
        .note(LEAST)
        .put(Slot::ServiceTemperature, 100.0)
        .put(Slot::MeltingTemperature, 162.0)
        .put(Slot::MeltingEnd, 167.0)
        .put(Slot::HardnessShoreD, 70.0)
}

fn pc_abs() -> Grade {
    plastic("PC/ABS", [214, 216, 214])
        .about("Blend for housings")
        .density(1140.0)
        .young(2300.0)
        .poisson(0.36)
        .expansion(80.0)
        .conductivity(0.2)
        .heat_capacity(1300.0)
        .yields(54.0)
}

fn pe_hd() -> Grade {
    plastic("PE-HD", [240, 242, 240])
        .about("Creeps strongly under load")
        .also("HDPE")
        .from(PE)
        .density(955.0)
        .note("The maker says over 950")
        .young(1200.0)
        .note(LEAST)
        .usual_poisson(0.42)
        .expansion(190.0)
        .note("Middle of 150 to 230")
        .conductivity(0.4)
        .heat_capacity(1900.0)
        .yields(27.0)
        .note(LEAST)
        .put(Slot::ServiceTemperature, 80.0)
        .put(Slot::MeltingTemperature, 130.0)
        .put(Slot::MeltingEnd, 135.0)
        .put(Slot::HardnessShoreD, 65.0)
}

fn pvc() -> Grade {
    plastic("PVC-U", [150, 156, 160])
        .about("Rigid")
        .from(PVC)
        .density(1450.0)
        .young(3000.0)
        .usual_poisson(0.38)
        .expansion(80.0)
        .conductivity(0.2)
        .yields(45.0)
        .put(Slot::ServiceTemperature, 60.0)
        .put(Slot::HardnessShoreD, 79.0)
        .unchecked()
        .heat_capacity(1000.0)
}

fn pmma() -> Grade {
    plastic("PMMA", [226, 236, 242])
        .about("Brittle, clear")
        .also("acrylic glass")
        .from(PMMA)
        .density(1190.0)
        .young(3300.0)
        .note("For a short load; the maker allows 5 to 10 MPa for a load that stays")
        .poisson(0.37)
        .expansion(70.0)
        .note("Mean from 0 to 50 \u{b0}C")
        .conductivity(0.19)
        .heat_capacity(1470.0)
        .tensile(80.0)
        .note("Cast sheet; extruded sheet 72")
        .compressive(110.0)
        .put(Slot::ServiceTemperature, 80.0)
        .note("Cast sheet; extruded sheet 70")
}

/// Of the maker nothing but the melt is known (`melts.rs`).
fn ps() -> Grade {
    plastic("PS", [234, 238, 240])
        .about("Clear, stiff and brittle; flows easily into thin walls")
        .also("polystyrene, GPPS")
        .unchecked()
        .density(1050.0)
        .young(3200.0)
        .usual_poisson(0.35)
        .expansion(70.0)
        .conductivity(0.16)
        .heat_capacity(1300.0)
        .tensile(45.0)
}

fn pa66_gf30() -> Grade {
    grade(Family::Plastic, FILLED, "PA66-GF30", [70, 72, 74])
        .about(
            "30 % short glass fibre, dry; along the fibres, clearly softer and weaker across them",
        )
        .from(PA66_GF30)
        .density(1363.0)
        .young(9600.0)
        .note("Conditioned at 50 % humidity 6600")
        .usual_poisson(0.36)
        .expansion(28.0)
        .note("Along the fibres; across them 88")
        .tensile(185.0)
        .note("Conditioned at 50 % humidity 120")
        .put(Slot::MeltingTemperature, 260.0)
        .unchecked()
        .conductivity(0.3)
        .heat_capacity(1500.0)
}

fn pp_gf30() -> Grade {
    grade(Family::Plastic, FILLED, "PP-GF30", [80, 82, 84])
        .about("30 % short glass fibre; along the fibres, clearly softer and weaker across them")
        .density(1120.0)
        .young(6500.0)
        .poisson(0.36)
        .expansion(40.0)
        .conductivity(0.3)
        .heat_capacity(1500.0)
        .tensile(80.0)
}
