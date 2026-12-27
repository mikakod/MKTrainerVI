//! Small ID sets for the three loot categories. No object names or spawn catalog.
//! Apply the normal size check even when a local text label isn't available.

const CASH: &[u64] = &[
    0x00166c1b745e5fdc, 0x027f7d402d6e72c6, 0x02f0a54edc3001d2, 0x04aeb13b59c6e82e, 0x12607dc663aba62b,
    0x12ed3c80efe31982, 0x157af4612453b94d, 0x15dccfa9f434cec0, 0x1b9e4562bff03b2d, 0x1c98ead6bdf2e1c0,
    0x2575665343c693a1, 0x2632e088bd1407d0, 0x2c37480b03dc38a5, 0x30310b5ae0cb1aa4, 0x30e15b4281c35fcc,
    0x36b249628227c613, 0x431d7d57b87b378b, 0x48500d6821aed6d1, 0x4ac0c875d0ca22b7, 0x4e4444de3d1f0f47,
    0x511584c421a8e33d, 0x5470c83cd5d34ab5, 0x553e0b96439b7133, 0x5bb1ae42914d08d8, 0x617e94ed99dbb5b7,
    0x6aeb78e1d02e5460, 0x6e0051f4509277b7, 0x7b6fee9fca26241b, 0x7c2a6834e8126ebc, 0x81fab28497da359f,
    0x835467d409dec45f, 0x8670cff00e6a21a2, 0x87404901322ae615, 0x87f3b035a37f98a9, 0x884751523f96748e,
    0x8b5502d98833ce5c, 0x91cc55ce0e33bbe7, 0x921fb7a55d944568, 0x96cbfc2474941578, 0x9dc7edd22058f113,
    0xa52eb6ee3d6d2989, 0xa5326f494a987d8e, 0xa58f01eedea115e1, 0xa696888355e27d7a, 0xabbc0cd7075a8806,
    0xae71564f11742e5c, 0xb8f7f201163058e3, 0xb8fa34730fdba268, 0xbd2a16e130122f21, 0xbdc9610ca967b2bb,
    0xc245a457a083b27e, 0xc26a2b3d3a5547a3, 0xc57fe813904663c6, 0xc5a418b61a19ee87, 0xc8ebed70abe6c7a3,
    0xca4e518498614264, 0xcd618c56171950a2, 0xcfc2061a2f863a6c, 0xd0eb066852f87a30, 0xd3d3cfca17d54a6d,
    0xd57bf67beb13d7e3, 0xd9d20d66c1f566c0, 0xdbfb63bd2bff9b7c, 0xdfbad4ae3de8d159, 0xe0135c7803f691db,
    0xe80fa4f45c021b76, 0xec89c3851495ac43, 0xefffd54f1d2716a5, 0xf2e15962d75a9d9b,
];

const DRUGS: &[u64] = &[
    0x016d1aeb8a3e48d9, 0x038649e16d674e41, 0x04307f7deadba56e, 0x051efcb362beacf6, 0x0c7feceede0b0bf3,
    0x0d5463f7d4211a97, 0x0e1581dc72d008cb, 0x104d2b865ef20eb4, 0x13079b41246ad0f4, 0x1615292000043bef,
    0x16b312c6f3674c22, 0x17ffcf792b72aa62, 0x1ec37780e3c45958, 0x2164fa1cd1a7f89e, 0x26603015ce3fedcd,
    0x28a45068a89e6a30, 0x2b87b915fce0a826, 0x303a0f13d03c920c, 0x32811d205e67338f, 0x33812feada58ab2f,
    0x357d9fc551b59fab, 0x3599c138b724163d, 0x35aafbc13420f7a2, 0x363938ab922d9d61, 0x3b0611ad0444f2ba,
    0x3bbcbd0672779cfc, 0x3ef9a89208168a18, 0x4158aedb885b1b90, 0x434cdf4ceee71ba4, 0x43d7f2a355812703,
    0x455f186978c60f40, 0x4622341466e1fc28, 0x4719b6e5bd8a3606, 0x472204410b2b3264, 0x47ef52525fe7f761,
    0x490cd0445d57c496, 0x4970ea7bae42f659, 0x4a18df4d770232cf, 0x4b0c6c2e2cf40422, 0x4be895b7477aa36d,
    0x4d0f0290441aad9c, 0x4d6ed82bf0dd38ba, 0x4de5deb932f37d1d, 0x4e62bdd06053df86, 0x4ec013d79036f47a,
    0x4ff9811e97461bc4, 0x524368188c029edd, 0x52ef822b1c93445e, 0x53f5c08b01e85891, 0x541ba149ffb1fa5f,
    0x548d15c3c445a89f, 0x567cd8770e532bff, 0x568ce4a92338c821, 0x5851f11690fb670d, 0x58d85304d236bef9,
    0x5ceff54e5b1a74d6, 0x5d3e5f88ecf05a3b, 0x5d62e8f6963486f7, 0x615ba012cd467ea0, 0x630a02f912411e19,
    0x6607ce152414510d, 0x6617d8869e9fb710, 0x67c553acbd0f2011, 0x691ecc350096067d, 0x6a89a5b51e14a836,
    0x6adfaa3ff0e97169, 0x6bdf3be8b668d5fc, 0x6c757bba9bb12ac9, 0x6ce1c77fc589bb0a, 0x6f4afdb4dd8a598a,
    0x700a7b9c80f38305, 0x75c0e77d3d2623a2, 0x76164614834380f5, 0x77f52cc7a05eced9, 0x79849da26d240df5,
    0x7d6958fc6a5841f0, 0x7d856b84e69e1ca2, 0x7ee6f846ba8a450a, 0x7fcaef706079f81d, 0x80a526f2a6d05da5,
    0x8269ace9721085a8, 0x82d2bd3dc1577571, 0x83429209b6fc3e72, 0x85b5288191c3c2e5, 0x867e1b6c3a15deaa,
    0x887c0f3f77fccee3, 0x893f9f9f9d6fb945, 0x899f88064350c62b, 0x8b4255241c7e926b, 0x8b5b47ac596e9d4b,
    0x8dc531f6c22345cc, 0x927758fc6b6fb20f, 0x9388d440565abc5c, 0x95f6bad536b4a921, 0x984f3de9f93ee2cd,
    0x99b4d5245434442a, 0x9c09a1d8fae85964, 0x9cc548878b946228, 0x9dd354f039c69ec7, 0x9e7a1b9f38b7351a,
    0xa1360bd78b054a34, 0xaa638f647df0f4a2, 0xab291f1a62bea86e, 0xab90189954b8c716, 0xad2b7b53c26f258f,
    0xafebb704c10bc543, 0xb044a4e8456d5a52, 0xb0f9dd4f667a14f4, 0xb10ef961c4c815de, 0xb1dbbdcb99195042,
    0xb21710aa14460e7a, 0xb4378af80423e403, 0xb70b0947ad626e7b, 0xb8332a1fe58bbbe5, 0xb8bcd8e9ec45fa19,
    0xbc1db4ad7d972c45, 0xbd1775334162f3b8, 0xbf4ac35963d6ace0, 0xbfdf65770fcbd8f1, 0xc02b1330023c3c80,
    0xc1f8dc3147edb022, 0xc30f0f73b9e48edc, 0xc53d71fb61815181, 0xc5e048f2ddc454fc, 0xc6ac00280b7d64a4,
    0xc7924fdd56cabdd3, 0xcb292e2f21d6acb0, 0xcb7fe2b89b1dee5b, 0xcbb396010e97bbd7, 0xce8ce8ed11d0ffb6,
    0xcf1d469cf5d2c1cd, 0xd1833850aa6f45c3, 0xd1a28bf084e47a62, 0xd272163847a7e566, 0xd37ea736c7f04d42,
    0xd7ae531447007352, 0xdb571ec1d236377b, 0xdddcf9c971efc8d6, 0xdef3ce73c3797d54, 0xe01f4f23503e893d,
    0xe116ed4a3a22b666, 0xe28fe562d82af8b9, 0xe2b0350a79358807, 0xe362ea8d391c3ff2, 0xe404ecfb18558d27,
    0xe9228e95706f4b54, 0xe9b93d92c153ecb5, 0xf074d85d9b242dde, 0xf07fc2e9b31bb30e, 0xf157245f689e1e66,
    0xf176ef24b6b21dd2, 0xf2accc956add5ac5, 0xf57ee9c395ad3e4e, 0xf64b15dc0f3503a6, 0xf6c9062e4c7011b0,
    0xf9822dfb74a3455c, 0xfb944fcd54e3723e, 0xfce4bbc49123acf3, 0xfd5a7f0ef966388f, 0xfd7a94e8cdad5265,
    0xfd9524db2f9e8205, 0xfea9400351925f69, 0xfef1749cf0d705e6, 0xff43a6ab35e7764b,
];

const PICKUP: &[u64] = &[
    0x1375e95909f28a84, 0x1a70b80eecd50dd1, 0x1b9ed2f74831c1d8, 0x1f353bf435721dc1, 0x20962d8929221c11,
    0x2e6c9d3e7ad3e4eb, 0x2f3380cd3933a2ac, 0x38a7082e96254be9, 0x3da9aa6bc6767fc7, 0x473f10dc141734ab,
    0x4ccb986ab315cfee, 0x4d16993fddd6f512, 0x599db941d5018b2d, 0x60a582417157e9a3, 0x69e3a66800bb29a6,
    0x715c3aee6d3d34fc, 0x726522ce052c82b7, 0x773e2396b821f75f, 0x79b97c9d7d19d8f3, 0x806b57ecf7eb6849,
    0x8d1f521ceaa60856, 0x92354827de605f17, 0x9449742ed5d766bc, 0x94efbe20a5f52ac3, 0xa743de45b2382b23,
    0xacddd42279acbcb6, 0xb06a4d144da74d2d, 0xbb710e9c6d5eddec, 0xc14addd420a1f985, 0xc4aae7c26b5730fb,
    0xc7f1c1e1717eec45, 0xd18cb3a6ccff4fa9, 0xd58c5b59ae8a7e9c, 0xd6993df230db8a9d, 0xd748ae35c7f3e58a,
    0xe0da7376852ea1fa, 0xe888f3b111ed7da2,
];

pub(crate) fn category(id: u64) -> Option<(&'static str, u32)> {
    if CASH.binary_search(&id).is_ok() { Some(("cash", 0x40ff60)) }
    else if DRUGS.binary_search(&id).is_ok() { Some(("drugs", 0xff20d9)) }
    else if PICKUP.binary_search(&id).is_ok() { Some(("pickup", 0x40eeff)) }
    else { None }
}

pub(crate) fn weapon(id: u64) -> &'static str {
    match id {
        0xd347a00a3f13ac71 | 0xed10487474168c63 => "SMG",
        0x1edb6b237344f4b2 | 0xeaf18faf9bcc5a1a | 0xf142503c6b775ad8 => "pistol",
        0xcf9b2463ba37a1a6 | 0xf7115110228bf2e5 => "rifle",
        0x5de21172d954b5b1 | 0x91c7cd3336e1e855 => "shotgun",
        _ => "weapon",
    }
}

#[test]
fn fallback_ids_are_unique_and_sorted() {
    let mut ids = std::collections::HashSet::new();
    for (group, label) in [(CASH, "cash"), (DRUGS, "drugs"), (PICKUP, "pickup")] {
        assert!(group.is_sorted());
        for &id in group {
            assert!(ids.insert(id));
            assert_eq!(category(id).unwrap().0, label);
        }
    }
    assert!(category(0).is_none());
}
