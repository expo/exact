//! Failures the checks of the readers and of the bake must refuse.

/// A behaviour broken on purpose, for the check that must refuse it. Only a
/// development build plants one.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seed {
    /// Every file decoded, whatever the memo holds.
    DecodeAll,
    /// The directory the files are in written into each record.
    RootInRecord,
    /// Each picture's record digest written into its facts.
    DigestInFacts,
    /// No colour copied into transparent texels.
    NoBleed,
    /// No border around a linear picture's rectangles.
    NoBorder,
    /// Groups packed into one another's layers.
    GroupsShareLayers,
    /// Checksums (CRC, Adler) not compared.
    ChecksumsUnchecked,
    /// A zero width or height taken.
    ZeroDimension,
    /// A sixteen-bit sample cut to its high byte, not rounded.
    SixteenTruncated,
    /// A declared or named path not looked for among the files.
    MissingUnchecked,
    /// A declaration's kind not compared with its file's.
    KindUnchecked,
    /// No two names' ids compared.
    IdsUnchecked,
    /// Code sounds' names left out of the collision check.
    CodeSoundsIgnored,
    /// No nearest name offered.
    NearestNone,
    /// No delivered budget compared.
    BudgetUnchecked,
    /// No pool compared with its groups' layers or its limit.
    PoolUnchecked,
    /// No picture compared with a layer's size.
    LayerUnchecked,
    /// The facts of a path declared twice: the first declaration's alone.
    FirstFactsRow,
    /// Each rectangle bled in the picture it is cut from, not in its own slot.
    BleedInSource,
    /// A record on disk or in the memo taken because it is there.
    RecordTrusted,
    /// A layout's sheet held before it is compared with its layer.
    RefusedAfterHeld,
    /// A bled colour left out where it is not among the colours of a picture
    /// of at most 256.
    PaletteHeld,
    /// Every temporary file named `<path>.part`, and no lock taken.
    SharedPart,
    /// No lock taken on the output directory.
    Unlocked,
    /// A temporary file a killed bake left kept.
    LeftoversKept,
    /// One entry of the asset input directory reports an error.
    WalkEntryError,
    /// One entry reports an error while old temporary files are removed.
    CleanupEntryError,
    /// A rectangle's name not looked for among its picture's.
    RectUnchecked,
    /// A linear picture's border set around the file alone, its rectangles
    /// side by side within it.
    BorderAroundFile,
    /// A handle's kind not compared with whether its picture is kept whole.
    WholeUnchecked,
    /// A picture kept whole charged to the ledger once, whatever its keepers.
    KeepersOnce,
}

/// The seed a bake runs with: none, outside a development build.
#[derive(Clone, Copy, Default)]
pub struct Seeds(#[cfg(debug_assertions)] Option<Seed>);

impl Seeds {
    /// A bake with `seed` planted.
    #[cfg(debug_assertions)]
    #[doc(hidden)]
    pub fn seeded(seed: Seed) -> Seeds {
        Seeds(Some(seed))
    }

    #[doc(hidden)]
    pub fn has(self, _seed: Seed) -> bool {
        #[cfg(debug_assertions)]
        return self.0 == Some(_seed);
        #[cfg(not(debug_assertions))]
        false
    }
}
