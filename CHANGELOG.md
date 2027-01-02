# Changelog

All notable changes to this project will be documented in this file. See [Conventional Commits](https://conventionalcommits.org) for commit guidelines.

## [0.3.0](https://github.com/SolverForge/solverforge-studio/compare/v0.2.5...v0.3.0) (2027-01-02)


### Features

* **chat:** copy messages, links and digests from a menu ([29cc869](https://github.com/SolverForge/solverforge-studio/commit/29cc869862df81c4c4be3fbff78cd292316703dc))
* **menus:** cover plan changes, loads, profiles and past messages ([a065bbf](https://github.com/SolverForge/solverforge-studio/commit/a065bbf528b95a3cf931ae964bfe86099092d8dc))
* **menus:** describe a record's actions once for every surface ([c3a5ff7](https://github.com/SolverForge/solverforge-studio/commit/c3a5ff794ad9e35b5b7def5e9c57d11e679a9ce2))
* **menus:** open the edit menu of a text field from the keyboard ([083318a](https://github.com/SolverForge/solverforge-studio/commit/083318a4679704031d4b0c0344c16d9943863936))
* **plans:** answer a right-click on plans, maps and grids ([7cb8357](https://github.com/SolverForge/solverforge-studio/commit/7cb835743759d050bd532d63f9314718263912a8))
* **tables:** offer every record's actions where it is listed ([677eced](https://github.com/SolverForge/solverforge-studio/commit/677eced876ce90decf719106ed6ac73197005c44))
* **web:** bind owner-only UI actions to the in-container project service ([240f969](https://github.com/SolverForge/solverforge-studio/commit/240f969eebcb3f96bf22acc6a41191d19fc95d1e))
* **web:** build and review generated models inside the appliance ([e490bc0](https://github.com/SolverForge/solverforge-studio/commit/e490bc0a716a6704190d76748decf5103cf72735))
* **web:** bundle Pi and verify its private RPC session before tagging ([cd76a9b](https://github.com/SolverForge/solverforge-studio/commit/cd76a9be0dc9a3080973b7071acb3d494ad0144f))
* **web:** download changed project copies from directory actions ([0efb975](https://github.com/SolverForge/solverforge-studio/commit/0efb9755b3e8aeb2b04722c1aa42b013f46ce717))
* **web:** launch a private persistent workspace with make web-run ([99cbf2d](https://github.com/SolverForge/solverforge-studio/commit/99cbf2d4430c554c534ee7dd87b9e65c4205f424))
* **web:** open the Studio QML workspace and stream local Pi turns ([36cc797](https://github.com/SolverForge/solverforge-studio/commit/36cc7970d8449b9fd0e2dae9a2e2f7a0180541a2))
* **web:** recover browser drafts and interrupted Pi event reads ([887c6db](https://github.com/SolverForge/solverforge-studio/commit/887c6db7d72a236574d346236fbd1dc70728d528))
* **web:** replay both sample optimizers against one packaged judge ([22dd153](https://github.com/SolverForge/solverforge-studio/commit/22dd153fd6868c33e75b3e8d6fcb3a7ca66e0d10))
* **web:** run resource-limited native solves without a host user bus ([126a70b](https://github.com/SolverForge/solverforge-studio/commit/126a70b7487e544cf9c220fd0afb7d992cbdc00e))
* **web:** send image attachments to Pi and recover unconfirmed input ([6844961](https://github.com/SolverForge/solverforge-studio/commit/6844961ab57e57962c76db02ba45236a4fac5402))
* **web:** serve versioned Qt assets from a native Rust host ([419b100](https://github.com/SolverForge/solverforge-studio/commit/419b100ebd0285e9ab367e1ac88e42c617760f14))
* **web:** transfer project copies, plans, profiles and source through the browser ([29db5cc](https://github.com/SolverForge/solverforge-studio/commit/29db5cc5661c324ecc103e4d399d7b86e158ae91))


### Bug Fixes

* **archive:** reach the archive path with Tab ([31668ac](https://github.com/SolverForge/solverforge-studio/commit/31668acc613d9ef03ea284ce21e6a0defcbdb0a0))
* **ci:** let Cargo execute build scripts in the Docker custom model test ([81082df](https://github.com/SolverForge/solverforge-studio/commit/81082dfb1a8593cea4eb2e0e4153c4b0d91bd292))
* **datasets:** copy a dataset without measuring its roads ([5464591](https://github.com/SolverForge/solverforge-studio/commit/5464591573e212d033cf57e83aeccc139ea6efd8))
* **menus:** give the keyboard back to the record ([33fe203](https://github.com/SolverForge/solverforge-studio/commit/33fe203173b4ea4347097e9aca29a2157ac0f40c))
* **menus:** pass qmllint on Qt 6.9 ([b1833f4](https://github.com/SolverForge/solverforge-studio/commit/b1833f4277e0b77f3e5937758903e9c3b5b7ea70))
* **projects:** say when a folder cannot be opened ([96fd40d](https://github.com/SolverForge/solverforge-studio/commit/96fd40d1434f2e993dcfd3818eaf98917285ef9e))
* **release:** keep Forgejo Windows independent of publication ([212f4f3](https://github.com/SolverForge/solverforge-studio/commit/212f4f3cdab30d93b812fdf95a4c77100ce78c32))
* **tables:** ignore a record shortcut when no row is selected ([d8add9c](https://github.com/SolverForge/solverforge-studio/commit/d8add9c72602fb46ddd0bb72761ef0325f655ac7))
* **web:** verify bundled crate sources against Cargo.lock across registry caches ([08d8f6b](https://github.com/SolverForge/solverforge-studio/commit/08d8f6b4edf13b5210c07ecf88a33f3e91ffbfbe))
* **web:** wait for first service startup on slow volumes ([f1ebed0](https://github.com/SolverForge/solverforge-studio/commit/f1ebed03d99eb6b0a4adb0a0f833d7a303f996a5))


### Performance Improvements

* **web:** optimize both sides of the WebAssembly link ([20b7908](https://github.com/SolverForge/solverforge-studio/commit/20b79080be1effbe2e7d674b0041cb3c94c9fc4d))


### Code Refactoring

* **service:** preserve request identity across UI retries ([07eba57](https://github.com/SolverForge/solverforge-studio/commit/07eba579ae5b7160a6014ccdb2911e11e7fd23c5))
* **service:** share native investigation orchestration across UI clients ([1394d2c](https://github.com/SolverForge/solverforge-studio/commit/1394d2c38903e9c0ffaa4a3b4bc5a45f60fd419f))
* **studio:** separate the Qt library from desktop startup ([e3578d6](https://github.com/SolverForge/solverforge-studio/commit/e3578d652937deceb5c103a48899ef3a2fc37df0))


### Documentation

* describe record menus and record their rules ([a6398e9](https://github.com/SolverForge/solverforge-studio/commit/a6398e964cf83504ca74899409d4cdeedb5d7919))
* **readme:** show the model and run context menus ([cbd7913](https://github.com/SolverForge/solverforge-studio/commit/cbd7913d500bcf6ca14608b651d5689a630d588d))
* say where the menus answer the keyboard ([3390745](https://github.com/SolverForge/solverforge-studio/commit/33907455cb5dbda63f9f394a267b693817330857))
* **web:** explain the local Pi workspace and its trust boundary ([f057b4b](https://github.com/SolverForge/solverforge-studio/commit/f057b4b19e7df33cfc4fd6405c132ca9065c134d))


## [0.2.5](https://github.com/SolverForge/solverforge-studio/compare/v0.2.2...v0.2.5) (2026-12-28)


### Features

* **admission:** bind run and matrix submissions to their previews ([b82e7f5](https://github.com/SolverForge/solverforge-studio/commit/b82e7f569d3f44e7d8277ed2ee6d4a205b9e39d5))
* **cli:** allow catalog work without a directory ([9a51349](https://github.com/SolverForge/solverforge-studio/commit/9a5134945c8666675e110706d0b34dabf360a421))
* **commands:** expose formulation checks and input associations ([0cfede5](https://github.com/SolverForge/solverforge-studio/commit/0cfede51646e8f3dbf24161eb19610456c42a7d1))
* **datasets:** identify related runs by date, status and owner ([7e721fb](https://github.com/SolverForge/solverforge-studio/commit/7e721fbe916b5a8d855bbf29187a3ff731ceb054))
* **datasets:** retain original imports and revision provenance ([465a96d](https://github.com/SolverForge/solverforge-studio/commit/465a96d072b1335e34b6de69bc040d2b2150bd06))
* **datasets:** show how each past use ended ([f5457ad](https://github.com/SolverForge/solverforge-studio/commit/f5457ad1029fcc65b5a49280985540ea286c234e))
* **datasets:** tell inputs apart and import without a model ([34fc736](https://github.com/SolverForge/solverforge-studio/commit/34fc736b834ef880ab45ae5ae178662ee87817a7))
* **deletion:** open the records that block a deletion ([f30b113](https://github.com/SolverForge/solverforge-studio/commit/f30b1134fcd32bb8aa374a3d558375b1090866da))
* **experiments:** choose a verified formulation per input revision ([d320631](https://github.com/SolverForge/solverforge-studio/commit/d3206310e87f0277608f736b40be6927b08a092c))
* **experiments:** list experiments in the common table and count failures ([b79eff8](https://github.com/SolverForge/solverforge-studio/commit/b79eff82b64bec3436437f634ec4aac9f1d8423e))
* **experiments:** pin each admitted repeat to its execution ([9aa9b3d](https://github.com/SolverForge/solverforge-studio/commit/9aa9b3db0585f2ae114383e9f9a97b5566dae22a))
* **experiments:** show each repeat as an octagon and say when versions tie ([761266a](https://github.com/SolverForge/solverforge-studio/commit/761266a529ab06ae54452c93f9f39abcdcf454b5))
* **experiments:** show how each version searched the selected input ([50ebf7c](https://github.com/SolverForge/solverforge-studio/commit/50ebf7c430cd87bba1bc4027976f5ba677f632c9))
* **experiments:** start from an input, a version or marked runs ([318f045](https://github.com/SolverForge/solverforge-studio/commit/318f045f7805a6bd6999562112c6f81ea45d714f))
* **formulations:** find older solves and verify their actual inputs ([6ae6294](https://github.com/SolverForge/solverforge-studio/commit/6ae629456aebb015690402b0a9d7e7a3d70c6af9))
* **formulations:** link the check of a finished solve ([397149d](https://github.com/SolverForge/solverforge-studio/commit/397149df27b557d1a81c53b439e463907f3d142a))
* **formulations:** link verified checks without copying a plan ([1ed542b](https://github.com/SolverForge/solverforge-studio/commit/1ed542bf135e9e10291c05e3c49840285dff38bf))
* **formulations:** retain original executions and expose them in Runs ([498db7e](https://github.com/SolverForge/solverforge-studio/commit/498db7e2cb34707100c57906cdc99e3fd32a9c29))
* **formulations:** show the version, what the mapping covers and how to check a plan ([32a399d](https://github.com/SolverForge/solverforge-studio/commit/32a399d72bf95472de5b4df99fd4b8f9542e5d78))
* **history:** navigate inputs and their uses in both directions ([3593dc7](https://github.com/SolverForge/solverforge-studio/commit/3593dc7a1c8ef06ad47d38754bb75e2a9b85fe82))
* **history:** pin submitted revisions and retain prepared execution inputs ([c2e4952](https://github.com/SolverForge/solverforge-studio/commit/c2e4952d2e93c9f8625d8dc218d5d75f022cd295))
* **library:** initialize examples at startup and model registration ([279ae6b](https://github.com/SolverForge/solverforge-studio/commit/279ae6bde6689dc323d1a2a7d3a69283ff63b593))
* **models:** compare models and profiles in the shared table ([001d501](https://github.com/SolverForge/solverforge-studio/commit/001d5011e333f4cc882067290b1bd43052dee13a))
* **models:** drop titles and show how each run ended ([f5b194c](https://github.com/SolverForge/solverforge-studio/commit/f5b194c2c3a89315e95d1611ef4bdc5a9cab3fdd))
* **models:** separate engine removal from deleting saved work ([c1f3950](https://github.com/SolverForge/solverforge-studio/commit/c1f39509b9e5b7eec2bc6184a4d0ffec43a1359e))
* **plans:** say that every plan edit saves a new dataset ([de9bb03](https://github.com/SolverForge/solverforge-studio/commit/de9bb03673f2e3df2b6775a937a9aafc240e03b3))
* **problems:** separate linked inputs from historical use ([8331af8](https://github.com/SolverForge/solverforge-studio/commit/8331af8f1f8dcb0b05bf9e6b9e80594e8ef25fba))
* **problems:** start runs from a Problem and list its work in the common table ([e682d13](https://github.com/SolverForge/solverforge-studio/commit/e682d13e9b4c9037f49fe5738361e874e520f191))
* **runs:** add missing data from the run being set up ([df00141](https://github.com/SolverForge/solverforge-studio/commit/df00141696a7c84462670375ae6d9c788081c807))
* **runs:** compare what changed and chart solves over their table ([fc65ffd](https://github.com/SolverForge/solverforge-studio/commit/fc65ffde40a5bae48919ad0de2d876250bbcc3d1))
* **runs:** open a run on its plan and the reasons for it ([7e54727](https://github.com/SolverForge/solverforge-studio/commit/7e54727141375ad761a17b3495e15c395565df65))
* **runs:** repeat and edit runs in one table ([7c75671](https://github.com/SolverForge/solverforge-studio/commit/7c7567166e1c8352ee569477e15bd7e3549163e5))
* **runs:** select a compatible optimizer independently of the input ([7c6316b](https://github.com/SolverForge/solverforge-studio/commit/7c6316baf48a0c843818755db70c4c744afdc923))
* **runs:** set one-run limits beside the plan ([f8a2b19](https://github.com/SolverForge/solverforge-studio/commit/f8a2b19d1480a92731fe792c8709e05fa0f30bf3))
* **runs:** tell inputs apart where they are chosen ([d65c9d4](https://github.com/SolverForge/solverforge-studio/commit/d65c9d4de0fb94ee07bd568d67d80c3c14eee52e))
* **service:** give every run, experiment and formulation one owning Problem ([a43050d](https://github.com/SolverForge/solverforge-studio/commit/a43050df42c173366615e541558b8a5b6e995a20))
* **service:** give problems versioned definitions and shared references ([48069d5](https://github.com/SolverForge/solverforge-studio/commit/48069d5fdb42d2ae850547e06cf1bb0e0a18360a))
* **service:** keep a Problem on the exact profile version it chose ([f7be26e](https://github.com/SolverForge/solverforge-studio/commit/f7be26e446565c702823cb2ad3ddc0aff87ea24f))
* **service:** keep a run being put together apart from what is viewed ([9884945](https://github.com/SolverForge/solverforge-studio/commit/98849458e2967234931b06d96de508d45d333fff))
* **service:** let a Problem prefer one of a shared model's profiles ([854c2f0](https://github.com/SolverForge/solverforge-studio/commit/854c2f0b67219b1b1c2ea1c71a94f0ffaba078e5))
* **service:** name what a Problem and a run used ([01424b1](https://github.com/SolverForge/solverforge-studio/commit/01424b118b188b15630aa65d53ac5727d8bb2a8c))
* **service:** open every recorded version of a formulation from stored content ([fae3ba1](https://github.com/SolverForge/solverforge-studio/commit/fae3ba161db3cdadcc1f83085bc2c40c9931f578))
* **service:** pin explicit problem revisions when admitting work ([b6f8dd3](https://github.com/SolverForge/solverforge-studio/commit/b6f8dd306fb51e9b6399834f48df9dd4a6bc67b1))
* **service:** reference verified reports and manage offline road storage ([1729f69](https://github.com/SolverForge/solverforge-studio/commit/1729f6999e48a4ffc8791fb51e70c00890296fc4))
* **service:** say what each dataset is in the index ([35097e5](https://github.com/SolverForge/solverforge-studio/commit/35097e5bf71e45c09a875b44256e35ed97f39fe9))
* **service:** say what each profile sets in the index ([51481b0](https://github.com/SolverForge/solverforge-studio/commit/51481b0435d4a5381f81a397ff97abf82f36a97a))
* **service:** select session directories separately from file snapshots ([5e464ed](https://github.com/SolverForge/solverforge-studio/commit/5e464ed8e1b903a97785c6c703b90beb1e0d3201))
* **service:** tell a Problem's runs apart and name who shares its data ([453d87f](https://github.com/SolverForge/solverforge-studio/commit/453d87fdfef9f51004682f5ac512e5a1d7af8b61))
* **studio:** browse problems without changing global catalog or chat scope ([7985dc9](https://github.com/SolverForge/solverforge-studio/commit/7985dc97973652b0aae3f588173b31e4e08d9115))
* **studio:** make a Problem the place its work lives ([9478cc6](https://github.com/SolverForge/solverforge-studio/commit/9478cc62d54b782d69500c06f0479e029bc47a19))
* **studio:** open model definitions without selecting work ([200e4a7](https://github.com/SolverForge/solverforge-studio/commit/200e4a790c5c1fc8cabe6947b66b030621232ec0))


### Bug Fixes

* **accessibility:** announce failures that were only drawn ([53da797](https://github.com/SolverForge/solverforge-studio/commit/53da797b51f7053047588812f5ad789ee76e2aa6))
* **admission:** require consent to the exact formulation checks ([a549194](https://github.com/SolverForge/solverforge-studio/commit/a549194183b7b40fe342f6d61adab5de2afacb16))
* **build:** locate Qt host tools and pass Qt 6.12 QML checks on Omarchy ([940ca26](https://github.com/SolverForge/solverforge-studio/commit/940ca269574d7feadc0745674399a39a0d89aae8))
* **chat:** preserve block identity when the streamed reply grows ([7a68ae4](https://github.com/SolverForge/solverforge-studio/commit/7a68ae4fa29f240bd9668b35058cb6d80a0a5322))
* **chat:** show a waiting prompt once and promote it by admission ID ([fafa0d4](https://github.com/SolverForge/solverforge-studio/commit/fafa0d42d3340583ba394e5742f6ee44b7b80a38))
* **ci:** reap both children of the installed launch check ([2a76b20](https://github.com/SolverForge/solverforge-studio/commit/2a76b2053c7a161543bdb6b6849747e1b456497c))
* **ci:** supply the offscreen Qt platform with the Windows driver ([f9eedcd](https://github.com/SolverForge/solverforge-studio/commit/f9eedcd71e80139eff90dd224a0b2ffc5d4b9584))
* **ci:** wait for service readiness without inferring the pipe from Bash ([e080b97](https://github.com/SolverForge/solverforge-studio/commit/e080b979ba1e0b58d60c9a0d2a8a5a0b4a68eed1))
* **cli:** emit required arrays even for optional-only tools ([6493eb8](https://github.com/SolverForge/solverforge-studio/commit/6493eb8be01b36634621ea42723ee6626ffe0cb9))
* **cli:** resolve directory requirements before editing the input schema ([28cbadc](https://github.com/SolverForge/solverforge-studio/commit/28cbadc2d59ce55b606a1236259dada936c54134))
* **compare:** require a common retained input and build for deltas ([3f20dfd](https://github.com/SolverForge/solverforge-studio/commit/3f20dfd710b3613112ebc7b518f9c7b7ad7f0ab4))
* **datasets:** keep actions and history in view on narrow screens ([f24c8e5](https://github.com/SolverForge/solverforge-studio/commit/f24c8e5ce186a4b30f744009c36a03a0a038c648))
* **datasets:** stop listing raw record ids under the name ([b5b5313](https://github.com/SolverForge/solverforge-studio/commit/b5b53139afc14dfdace816d5be5e64c48cab8d13))
* **experiments:** pass origin explicitly in Qt draft requests ([5567107](https://github.com/SolverForge/solverforge-studio/commit/5567107cf870e10d3da1e99250d23c9b08ce4afa))
* **experiments:** protect selected inputs and withhold ranks for missing runs ([bf19c51](https://github.com/SolverForge/solverforge-studio/commit/bf19c51efd84c45365a18c9be006a31bee2b3036))
* **experiments:** show one difference once ([d5dae4d](https://github.com/SolverForge/solverforge-studio/commit/d5dae4db53360206c71f0c7d0aa8223106cc064f))
* **experiments:** survive a column leaving before its cells ([46ed4ec](https://github.com/SolverForge/solverforge-studio/commit/46ed4ecefd1c2e5c72646961be39b3fd05776b78))
* **formulations:** keep the check controls inside the page ([1d75cdb](https://github.com/SolverForge/solverforge-studio/commit/1d75cdbb11677ca48f220a38f3dd9db36e4b040d))
* **history:** protect reserved revisions and identify removed sources ([cae5bea](https://github.com/SolverForge/solverforge-studio/commit/cae5bea25394afbc5c3ec1cf8ffe01bd60c723ba))
* **history:** recover missing experiment labels and repeat IDs from receipts ([eadb16e](https://github.com/SolverForge/solverforge-studio/commit/eadb16e0bc8d92ac401f104e9afaec80815986d0))
* **lifecycle:** recheck removal impact before changing history ([737c91e](https://github.com/SolverForge/solverforge-studio/commit/737c91e3d10536444b884595ab8935f2c9e388f4))
* **maps:** isolate offline checks and protect retained networks across restart ([3fabfec](https://github.com/SolverForge/solverforge-studio/commit/3fabfec4322f99a8e18c96c6ffbf3038eab7d73d))
* **navigation:** give up the keyboard when a page closes ([64f7063](https://github.com/SolverForge/solverforge-studio/commit/64f70636c82d8f8641735e703d97c394722c7c34))
* **navigation:** respect an explicit choice while restoring a workspace ([4d59ca9](https://github.com/SolverForge/solverforge-studio/commit/4d59ca9ea6b0d8c501f6b38ea98e41f542677d25))
* **navigation:** return to the list from an open Problem or file ([de57b62](https://github.com/SolverForge/solverforge-studio/commit/de57b62d81a1877239f1c7f88339983e25b786a0))
* **packaging:** support unified and split Qt Wayland plugins ([5d1bcd8](https://github.com/SolverForge/solverforge-studio/commit/5d1bcd8d588e97b3b7767132418559daa3a3cab3))
* **plans:** let every bar outlive its schedule row ([a884c5f](https://github.com/SolverForge/solverforge-studio/commit/a884c5f3c696a389ea6e67c0d42d3e2e888faa76))
* **plans:** say which shift went to whom ([78cd9f9](https://github.com/SolverForge/solverforge-studio/commit/78cd9f97a7f762e1bea264ab7db00b66cfde5640))
* **plans:** survive a schedule row leaving before its bars ([44d6f76](https://github.com/SolverForge/solverforge-studio/commit/44d6f76314253a2741722f29da056fadfaca155a))
* **privacy:** disclose road downloads before a list draws a route ([bb91447](https://github.com/SolverForge/solverforge-studio/commit/bb914473497a40ecb4df996325617f679b1644c0))
* **problems:** return to the list from a new Problem ([6cab7ec](https://github.com/SolverForge/solverforge-studio/commit/6cab7ecdb58581582835bc695a924cd4ea9b04cf))
* **release:** check out Forgejo candidates with Git Bash and match dispatch events ([4cc55df](https://github.com/SolverForge/solverforge-studio/commit/4cc55df3a0821766ff5952a304e2b8b6234b4cce))
* **release:** parse linked csemver headings and verify the Linux and Windows package set ([3d318b5](https://github.com/SolverForge/solverforge-studio/commit/3d318b578c70499d82c12eacc7c537d275bc99d2))
* **roster:** stop blaming staff for hours they cover ([86478e7](https://github.com/SolverForge/solverforge-studio/commit/86478e768412caf20bcc0fca460c1aeb06e67f39))
* **routing:** retain editable rows separately from measured travel ([47bca6e](https://github.com/SolverForge/solverforge-studio/commit/47bca6e0888c6f851293fee277c3dfd1d66025ca))
* **routing:** retain measured plans separately from source inputs ([efb5454](https://github.com/SolverForge/solverforge-studio/commit/efb5454bdeafeb09a0ec85cce68b6319ca7dbfa6))
* **runs:** fit the smallest window ([f73dd56](https://github.com/SolverForge/solverforge-studio/commit/f73dd56f11d6f4e948ff0d146d32c417528b81a4))
* **runs:** give the roster or its details the whole narrow page ([9ffe18a](https://github.com/SolverForge/solverforge-studio/commit/9ffe18aec4bbaab2b81830cab80d555e93df23e3))
* **runs:** keep state marks inside the table ([45d8f61](https://github.com/SolverForge/solverforge-studio/commit/45d8f6109784afb120052dbdc8acbfd4001f8dcf))
* **runs:** keep the selected row in view ([c5856c8](https://github.com/SolverForge/solverforge-studio/commit/c5856c80b5fbe8ee781abfa609f4e2df68b74b56))
* **runs:** make a marked run easy to see ([9bc522a](https://github.com/SolverForge/solverforge-studio/commit/9bc522a6099572bf52cc0a1154b117bfa32a9eda))
* **runs:** name the inputs being compared ([642792f](https://github.com/SolverForge/solverforge-studio/commit/642792fa7e19eb880546fdb21289098cd37a62f2))
* **runs:** name the version and input behind a formulation result ([504c2f4](https://github.com/SolverForge/solverforge-studio/commit/504c2f4a840efeece7a8c273c993bfbdb5ad2e56))
* **runs:** never show one run's evidence under another ([39291bb](https://github.com/SolverForge/solverforge-studio/commit/39291bbc18abe2a771929840b7ba2481c466be4f))
* **service:** keep parallel runs from losing the plan behind a score ([70b601a](https://github.com/SolverForge/solverforge-studio/commit/70b601ac71939fb383cb9085b60ea28caa76b905))
* **service:** omit analysis from list reads and preserve engine failure details ([cf0ca49](https://github.com/SolverForge/solverforge-studio/commit/cf0ca49227a57f69589cc080da2ab68125457367))
* **service:** report indicator differences without binary noise ([924c2b9](https://github.com/SolverForge/solverforge-studio/commit/924c2b9fec80221c875907621e19f653bdea579d))
* **studio:** color route stops by vehicle and round the route lines ([38b195f](https://github.com/SolverForge/solverforge-studio/commit/38b195f84bb9e678c2d49f403e7381ad91ed1466))
* **studio:** construct plan selectors at request time and expose offline maps ([5f4dad9](https://github.com/SolverForge/solverforge-studio/commit/5f4dad913a0b69ad6263d6c57527bbf6c363c738))
* **studio:** identify the source of plan inspection errors ([c8b37b6](https://github.com/SolverForge/solverforge-studio/commit/c8b37b6b7fd1b53b1b7f61e984678bccd90e37fa))
* **studio:** keep chat delivery, project snapshots and formulation reviews in sync ([4de6033](https://github.com/SolverForge/solverforge-studio/commit/4de6033964f8c8731e77892018697f2f5c12822e))
* **studio:** keep compiled interface text readable on Windows ([cf9aec4](https://github.com/SolverForge/solverforge-studio/commit/cf9aec4244cb412b27f03b9ebf91c84c8a4a8ed4))
* **studio:** keep map controls and cleanup confirmation in keyboard view ([4100939](https://github.com/SolverForge/solverforge-studio/commit/4100939f6976ca56baf1a49a7e3745fa34eb72e1))
* **studio:** keep problem actions visible and identify runs by dataset and time ([432745f](https://github.com/SolverForge/solverforge-studio/commit/432745f17f01adb6ad377e172e0034e11f73fd34))
* **studio:** remove the superseded chat workspace callback ([e295100](https://github.com/SolverForge/solverforge-studio/commit/e2951003042bd6c5b0e2621c4258050e8842b864))
* **studio:** show the product name once beside the brand ([52c6abc](https://github.com/SolverForge/solverforge-studio/commit/52c6abcd3687bf7868b0582056bac00b48819979))
* **tables:** keep every shown column inside a narrow window ([22892e0](https://github.com/SolverForge/solverforge-studio/commit/22892e04a10df48afc5d00383cc58efc401157b2))
* **tables:** mark rows with Ctrl and a click on the shipped Qt ([b258db9](https://github.com/SolverForge/solverforge-studio/commit/b258db903ce59be1a65e1b1879d101343e722bba))
* **tables:** reach every list from its search box ([c0cd8a9](https://github.com/SolverForge/solverforge-studio/commit/c0cd8a9da0521538258b7f4e6ec18de17f51f6b1))
* **trends:** show the recorded input and scoring basis for each point ([441b828](https://github.com/SolverForge/solverforge-studio/commit/441b828c10c24994619026cb403a6fa936635318))


### Performance Improvements

* **runs:** keep a long history quick to open and search ([d90c383](https://github.com/SolverForge/solverforge-studio/commit/d90c383fd249588a85bfdfb5be703b045eb9a2c6))
* **runs:** list thousands of runs without reading their matches ([11447c4](https://github.com/SolverForge/solverforge-studio/commit/11447c45d9eec258fa1ca37f727458290b08fae4))


### Code Refactoring

* **runs:** start every run from the Runs table ([752f72a](https://github.com/SolverForge/solverforge-studio/commit/752f72a443bd392f83553a83421065c5c3e2ae0a))


### Documentation

* **agents:** record where work can start ([a1cd394](https://github.com/SolverForge/solverforge-studio/commit/a1cd39435d6386b0e09ed405acf6f9da6f1d9107))
* describe Problem ownership, filing, profile preference and Trace ([0099f40](https://github.com/SolverForge/solverforge-studio/commit/0099f40ebf04a8f0937a15120d20eddeed289ae7))
* open the van loading sample through Search ([186fe75](https://github.com/SolverForge/solverforge-studio/commit/186fe75a65e45db9cca14e5183d667e7f3f811ef)), references [#295](https://github.com/SolverForge/solverforge-studio/issues/295)
* **plans:** show the current screens ([b459379](https://github.com/SolverForge/solverforge-studio/commit/b4593790a65842ad61047d420912bc125c7d8441))
* **readme:** embed the Studio explainer film ([fbeffd7](https://github.com/SolverForge/solverforge-studio/commit/fbeffd7bc1dddb9c3a2ad866f0a27cf578d2530e))
* **readme:** show checks for the tip of master ([3e70f13](https://github.com/SolverForge/solverforge-studio/commit/3e70f131e23d8defb4310b09da09f85b5e983d67))
* **readme:** show the current interface ([b62efeb](https://github.com/SolverForge/solverforge-studio/commit/b62efeb26bea0ce241dcfd2f380e00f84e9a8901))
* **readme:** show the current interface on Windows ([2f6b58a](https://github.com/SolverForge/solverforge-studio/commit/2f6b58a964d38065f05d17aec6438fb62145b1c9))
* **service:** describe formulation results and run drafts ([dafd66b](https://github.com/SolverForge/solverforge-studio/commit/dafd66bd3eb1179e709801fe163005ad5b19cb44))
* **studio:** distinguish problem identity from working directories ([c13d67a](https://github.com/SolverForge/solverforge-studio/commit/c13d67a91c6e1c85101ef298527a862651a2ff33))
* **studio:** show the colored stops in the route screenshots ([5658602](https://github.com/SolverForge/solverforge-studio/commit/565860294731f8f33219e2e5608b745d0cfd4c18))
* **studio:** show the current interface in the guides ([afbaec1](https://github.com/SolverForge/solverforge-studio/commit/afbaec1ab1606b81ef783f1410a0c87916598349))


## [0.2.4](https://github.com/SolverForge/solverforge-studio/compare/v0.2.2...v0.2.4) (2026-12-28)


### Features

* **admission:** bind run and matrix submissions to their previews ([b82e7f5](https://github.com/SolverForge/solverforge-studio/commit/b82e7f569d3f44e7d8277ed2ee6d4a205b9e39d5))
* **cli:** allow catalog work without a directory ([9a51349](https://github.com/SolverForge/solverforge-studio/commit/9a5134945c8666675e110706d0b34dabf360a421))
* **commands:** expose formulation checks and input associations ([0cfede5](https://github.com/SolverForge/solverforge-studio/commit/0cfede51646e8f3dbf24161eb19610456c42a7d1))
* **datasets:** identify related runs by date, status and owner ([7e721fb](https://github.com/SolverForge/solverforge-studio/commit/7e721fbe916b5a8d855bbf29187a3ff731ceb054))
* **datasets:** retain original imports and revision provenance ([465a96d](https://github.com/SolverForge/solverforge-studio/commit/465a96d072b1335e34b6de69bc040d2b2150bd06))
* **datasets:** show how each past use ended ([f5457ad](https://github.com/SolverForge/solverforge-studio/commit/f5457ad1029fcc65b5a49280985540ea286c234e))
* **datasets:** tell inputs apart and import without a model ([34fc736](https://github.com/SolverForge/solverforge-studio/commit/34fc736b834ef880ab45ae5ae178662ee87817a7))
* **deletion:** open the records that block a deletion ([f30b113](https://github.com/SolverForge/solverforge-studio/commit/f30b1134fcd32bb8aa374a3d558375b1090866da))
* **experiments:** choose a verified formulation per input revision ([d320631](https://github.com/SolverForge/solverforge-studio/commit/d3206310e87f0277608f736b40be6927b08a092c))
* **experiments:** list experiments in the common table and count failures ([b79eff8](https://github.com/SolverForge/solverforge-studio/commit/b79eff82b64bec3436437f634ec4aac9f1d8423e))
* **experiments:** pin each admitted repeat to its execution ([9aa9b3d](https://github.com/SolverForge/solverforge-studio/commit/9aa9b3db0585f2ae114383e9f9a97b5566dae22a))
* **experiments:** show each repeat as an octagon and say when versions tie ([761266a](https://github.com/SolverForge/solverforge-studio/commit/761266a529ab06ae54452c93f9f39abcdcf454b5))
* **experiments:** show how each version searched the selected input ([50ebf7c](https://github.com/SolverForge/solverforge-studio/commit/50ebf7c430cd87bba1bc4027976f5ba677f632c9))
* **experiments:** start from an input, a version or marked runs ([318f045](https://github.com/SolverForge/solverforge-studio/commit/318f045f7805a6bd6999562112c6f81ea45d714f))
* **formulations:** find older solves and verify their actual inputs ([6ae6294](https://github.com/SolverForge/solverforge-studio/commit/6ae629456aebb015690402b0a9d7e7a3d70c6af9))
* **formulations:** link the check of a finished solve ([397149d](https://github.com/SolverForge/solverforge-studio/commit/397149df27b557d1a81c53b439e463907f3d142a))
* **formulations:** link verified checks without copying a plan ([1ed542b](https://github.com/SolverForge/solverforge-studio/commit/1ed542bf135e9e10291c05e3c49840285dff38bf))
* **formulations:** retain original executions and expose them in Runs ([498db7e](https://github.com/SolverForge/solverforge-studio/commit/498db7e2cb34707100c57906cdc99e3fd32a9c29))
* **formulations:** show the version, what the mapping covers and how to check a plan ([32a399d](https://github.com/SolverForge/solverforge-studio/commit/32a399d72bf95472de5b4df99fd4b8f9542e5d78))
* **history:** navigate inputs and their uses in both directions ([3593dc7](https://github.com/SolverForge/solverforge-studio/commit/3593dc7a1c8ef06ad47d38754bb75e2a9b85fe82))
* **history:** pin submitted revisions and retain prepared execution inputs ([c2e4952](https://github.com/SolverForge/solverforge-studio/commit/c2e4952d2e93c9f8625d8dc218d5d75f022cd295))
* **library:** initialize examples at startup and model registration ([279ae6b](https://github.com/SolverForge/solverforge-studio/commit/279ae6bde6689dc323d1a2a7d3a69283ff63b593))
* **models:** compare models and profiles in the shared table ([001d501](https://github.com/SolverForge/solverforge-studio/commit/001d5011e333f4cc882067290b1bd43052dee13a))
* **models:** drop titles and show how each run ended ([f5b194c](https://github.com/SolverForge/solverforge-studio/commit/f5b194c2c3a89315e95d1611ef4bdc5a9cab3fdd))
* **models:** separate engine removal from deleting saved work ([c1f3950](https://github.com/SolverForge/solverforge-studio/commit/c1f39509b9e5b7eec2bc6184a4d0ffec43a1359e))
* **plans:** say that every plan edit saves a new dataset ([de9bb03](https://github.com/SolverForge/solverforge-studio/commit/de9bb03673f2e3df2b6775a937a9aafc240e03b3))
* **problems:** separate linked inputs from historical use ([8331af8](https://github.com/SolverForge/solverforge-studio/commit/8331af8f1f8dcb0b05bf9e6b9e80594e8ef25fba))
* **problems:** start runs from a Problem and list its work in the common table ([e682d13](https://github.com/SolverForge/solverforge-studio/commit/e682d13e9b4c9037f49fe5738361e874e520f191))
* **runs:** add missing data from the run being set up ([df00141](https://github.com/SolverForge/solverforge-studio/commit/df00141696a7c84462670375ae6d9c788081c807))
* **runs:** compare what changed and chart solves over their table ([fc65ffd](https://github.com/SolverForge/solverforge-studio/commit/fc65ffde40a5bae48919ad0de2d876250bbcc3d1))
* **runs:** open a run on its plan and the reasons for it ([7e54727](https://github.com/SolverForge/solverforge-studio/commit/7e54727141375ad761a17b3495e15c395565df65))
* **runs:** repeat and edit runs in one table ([7c75671](https://github.com/SolverForge/solverforge-studio/commit/7c7567166e1c8352ee569477e15bd7e3549163e5))
* **runs:** select a compatible optimizer independently of the input ([7c6316b](https://github.com/SolverForge/solverforge-studio/commit/7c6316baf48a0c843818755db70c4c744afdc923))
* **runs:** set one-run limits beside the plan ([f8a2b19](https://github.com/SolverForge/solverforge-studio/commit/f8a2b19d1480a92731fe792c8709e05fa0f30bf3))
* **runs:** tell inputs apart where they are chosen ([d65c9d4](https://github.com/SolverForge/solverforge-studio/commit/d65c9d4de0fb94ee07bd568d67d80c3c14eee52e))
* **service:** give every run, experiment and formulation one owning Problem ([a43050d](https://github.com/SolverForge/solverforge-studio/commit/a43050df42c173366615e541558b8a5b6e995a20))
* **service:** give problems versioned definitions and shared references ([48069d5](https://github.com/SolverForge/solverforge-studio/commit/48069d5fdb42d2ae850547e06cf1bb0e0a18360a))
* **service:** keep a Problem on the exact profile version it chose ([f7be26e](https://github.com/SolverForge/solverforge-studio/commit/f7be26e446565c702823cb2ad3ddc0aff87ea24f))
* **service:** keep a run being put together apart from what is viewed ([9884945](https://github.com/SolverForge/solverforge-studio/commit/98849458e2967234931b06d96de508d45d333fff))
* **service:** let a Problem prefer one of a shared model's profiles ([854c2f0](https://github.com/SolverForge/solverforge-studio/commit/854c2f0b67219b1b1c2ea1c71a94f0ffaba078e5))
* **service:** name what a Problem and a run used ([01424b1](https://github.com/SolverForge/solverforge-studio/commit/01424b118b188b15630aa65d53ac5727d8bb2a8c))
* **service:** open every recorded version of a formulation from stored content ([fae3ba1](https://github.com/SolverForge/solverforge-studio/commit/fae3ba161db3cdadcc1f83085bc2c40c9931f578))
* **service:** pin explicit problem revisions when admitting work ([b6f8dd3](https://github.com/SolverForge/solverforge-studio/commit/b6f8dd306fb51e9b6399834f48df9dd4a6bc67b1))
* **service:** reference verified reports and manage offline road storage ([1729f69](https://github.com/SolverForge/solverforge-studio/commit/1729f6999e48a4ffc8791fb51e70c00890296fc4))
* **service:** say what each dataset is in the index ([35097e5](https://github.com/SolverForge/solverforge-studio/commit/35097e5bf71e45c09a875b44256e35ed97f39fe9))
* **service:** say what each profile sets in the index ([51481b0](https://github.com/SolverForge/solverforge-studio/commit/51481b0435d4a5381f81a397ff97abf82f36a97a))
* **service:** select session directories separately from file snapshots ([5e464ed](https://github.com/SolverForge/solverforge-studio/commit/5e464ed8e1b903a97785c6c703b90beb1e0d3201))
* **service:** tell a Problem's runs apart and name who shares its data ([453d87f](https://github.com/SolverForge/solverforge-studio/commit/453d87fdfef9f51004682f5ac512e5a1d7af8b61))
* **studio:** browse problems without changing global catalog or chat scope ([7985dc9](https://github.com/SolverForge/solverforge-studio/commit/7985dc97973652b0aae3f588173b31e4e08d9115))
* **studio:** make a Problem the place its work lives ([9478cc6](https://github.com/SolverForge/solverforge-studio/commit/9478cc62d54b782d69500c06f0479e029bc47a19))
* **studio:** open model definitions without selecting work ([200e4a7](https://github.com/SolverForge/solverforge-studio/commit/200e4a790c5c1fc8cabe6947b66b030621232ec0))


### Bug Fixes

* **accessibility:** announce failures that were only drawn ([53da797](https://github.com/SolverForge/solverforge-studio/commit/53da797b51f7053047588812f5ad789ee76e2aa6))
* **admission:** require consent to the exact formulation checks ([a549194](https://github.com/SolverForge/solverforge-studio/commit/a549194183b7b40fe342f6d61adab5de2afacb16))
* **build:** locate Qt host tools and pass Qt 6.12 QML checks on Omarchy ([940ca26](https://github.com/SolverForge/solverforge-studio/commit/940ca269574d7feadc0745674399a39a0d89aae8))
* **chat:** preserve block identity when the streamed reply grows ([7a68ae4](https://github.com/SolverForge/solverforge-studio/commit/7a68ae4fa29f240bd9668b35058cb6d80a0a5322))
* **chat:** show a waiting prompt once and promote it by admission ID ([fafa0d4](https://github.com/SolverForge/solverforge-studio/commit/fafa0d42d3340583ba394e5742f6ee44b7b80a38))
* **ci:** reap both children of the installed launch check ([2a76b20](https://github.com/SolverForge/solverforge-studio/commit/2a76b2053c7a161543bdb6b6849747e1b456497c))
* **ci:** supply the offscreen Qt platform with the Windows driver ([f9eedcd](https://github.com/SolverForge/solverforge-studio/commit/f9eedcd71e80139eff90dd224a0b2ffc5d4b9584))
* **ci:** wait for service readiness without inferring the pipe from Bash ([e080b97](https://github.com/SolverForge/solverforge-studio/commit/e080b979ba1e0b58d60c9a0d2a8a5a0b4a68eed1))
* **cli:** emit required arrays even for optional-only tools ([6493eb8](https://github.com/SolverForge/solverforge-studio/commit/6493eb8be01b36634621ea42723ee6626ffe0cb9))
* **cli:** resolve directory requirements before editing the input schema ([28cbadc](https://github.com/SolverForge/solverforge-studio/commit/28cbadc2d59ce55b606a1236259dada936c54134))
* **compare:** require a common retained input and build for deltas ([3f20dfd](https://github.com/SolverForge/solverforge-studio/commit/3f20dfd710b3613112ebc7b518f9c7b7ad7f0ab4))
* **datasets:** keep actions and history in view on narrow screens ([f24c8e5](https://github.com/SolverForge/solverforge-studio/commit/f24c8e5ce186a4b30f744009c36a03a0a038c648))
* **datasets:** stop listing raw record ids under the name ([b5b5313](https://github.com/SolverForge/solverforge-studio/commit/b5b53139afc14dfdace816d5be5e64c48cab8d13))
* **experiments:** pass origin explicitly in Qt draft requests ([5567107](https://github.com/SolverForge/solverforge-studio/commit/5567107cf870e10d3da1e99250d23c9b08ce4afa))
* **experiments:** protect selected inputs and withhold ranks for missing runs ([bf19c51](https://github.com/SolverForge/solverforge-studio/commit/bf19c51efd84c45365a18c9be006a31bee2b3036))
* **experiments:** show one difference once ([d5dae4d](https://github.com/SolverForge/solverforge-studio/commit/d5dae4db53360206c71f0c7d0aa8223106cc064f))
* **experiments:** survive a column leaving before its cells ([46ed4ec](https://github.com/SolverForge/solverforge-studio/commit/46ed4ecefd1c2e5c72646961be39b3fd05776b78))
* **formulations:** keep the check controls inside the page ([1d75cdb](https://github.com/SolverForge/solverforge-studio/commit/1d75cdbb11677ca48f220a38f3dd9db36e4b040d))
* **history:** protect reserved revisions and identify removed sources ([cae5bea](https://github.com/SolverForge/solverforge-studio/commit/cae5bea25394afbc5c3ec1cf8ffe01bd60c723ba))
* **history:** recover missing experiment labels and repeat IDs from receipts ([eadb16e](https://github.com/SolverForge/solverforge-studio/commit/eadb16e0bc8d92ac401f104e9afaec80815986d0))
* **lifecycle:** recheck removal impact before changing history ([737c91e](https://github.com/SolverForge/solverforge-studio/commit/737c91e3d10536444b884595ab8935f2c9e388f4))
* **maps:** isolate offline checks and protect retained networks across restart ([3fabfec](https://github.com/SolverForge/solverforge-studio/commit/3fabfec4322f99a8e18c96c6ffbf3038eab7d73d))
* **navigation:** give up the keyboard when a page closes ([64f7063](https://github.com/SolverForge/solverforge-studio/commit/64f70636c82d8f8641735e703d97c394722c7c34))
* **navigation:** respect an explicit choice while restoring a workspace ([4d59ca9](https://github.com/SolverForge/solverforge-studio/commit/4d59ca9ea6b0d8c501f6b38ea98e41f542677d25))
* **navigation:** return to the list from an open Problem or file ([de57b62](https://github.com/SolverForge/solverforge-studio/commit/de57b62d81a1877239f1c7f88339983e25b786a0))
* **packaging:** support unified and split Qt Wayland plugins ([5d1bcd8](https://github.com/SolverForge/solverforge-studio/commit/5d1bcd8d588e97b3b7767132418559daa3a3cab3))
* **plans:** let every bar outlive its schedule row ([a884c5f](https://github.com/SolverForge/solverforge-studio/commit/a884c5f3c696a389ea6e67c0d42d3e2e888faa76))
* **plans:** say which shift went to whom ([78cd9f9](https://github.com/SolverForge/solverforge-studio/commit/78cd9f97a7f762e1bea264ab7db00b66cfde5640))
* **plans:** survive a schedule row leaving before its bars ([44d6f76](https://github.com/SolverForge/solverforge-studio/commit/44d6f76314253a2741722f29da056fadfaca155a))
* **privacy:** disclose road downloads before a list draws a route ([bb91447](https://github.com/SolverForge/solverforge-studio/commit/bb914473497a40ecb4df996325617f679b1644c0))
* **problems:** return to the list from a new Problem ([6cab7ec](https://github.com/SolverForge/solverforge-studio/commit/6cab7ecdb58581582835bc695a924cd4ea9b04cf))
* **release:** check out Forgejo candidates with Git Bash and match dispatch events ([4cc55df](https://github.com/SolverForge/solverforge-studio/commit/4cc55df3a0821766ff5952a304e2b8b6234b4cce))
* **release:** parse linked csemver headings and verify the Linux and Windows package set ([3d318b5](https://github.com/SolverForge/solverforge-studio/commit/3d318b578c70499d82c12eacc7c537d275bc99d2))
* **roster:** stop blaming staff for hours they cover ([86478e7](https://github.com/SolverForge/solverforge-studio/commit/86478e768412caf20bcc0fca460c1aeb06e67f39))
* **routing:** retain editable rows separately from measured travel ([47bca6e](https://github.com/SolverForge/solverforge-studio/commit/47bca6e0888c6f851293fee277c3dfd1d66025ca))
* **routing:** retain measured plans separately from source inputs ([efb5454](https://github.com/SolverForge/solverforge-studio/commit/efb5454bdeafeb09a0ec85cce68b6319ca7dbfa6))
* **runs:** fit the smallest window ([f73dd56](https://github.com/SolverForge/solverforge-studio/commit/f73dd56f11d6f4e948ff0d146d32c417528b81a4))
* **runs:** give the roster or its details the whole narrow page ([9ffe18a](https://github.com/SolverForge/solverforge-studio/commit/9ffe18aec4bbaab2b81830cab80d555e93df23e3))
* **runs:** keep state marks inside the table ([45d8f61](https://github.com/SolverForge/solverforge-studio/commit/45d8f6109784afb120052dbdc8acbfd4001f8dcf))
* **runs:** keep the selected row in view ([c5856c8](https://github.com/SolverForge/solverforge-studio/commit/c5856c80b5fbe8ee781abfa609f4e2df68b74b56))
* **runs:** make a marked run easy to see ([9bc522a](https://github.com/SolverForge/solverforge-studio/commit/9bc522a6099572bf52cc0a1154b117bfa32a9eda))
* **runs:** name the inputs being compared ([642792f](https://github.com/SolverForge/solverforge-studio/commit/642792fa7e19eb880546fdb21289098cd37a62f2))
* **runs:** name the version and input behind a formulation result ([504c2f4](https://github.com/SolverForge/solverforge-studio/commit/504c2f4a840efeece7a8c273c993bfbdb5ad2e56))
* **service:** keep parallel runs from losing the plan behind a score ([70b601a](https://github.com/SolverForge/solverforge-studio/commit/70b601ac71939fb383cb9085b60ea28caa76b905))
* **service:** omit analysis from list reads and preserve engine failure details ([cf0ca49](https://github.com/SolverForge/solverforge-studio/commit/cf0ca49227a57f69589cc080da2ab68125457367))
* **service:** report indicator differences without binary noise ([924c2b9](https://github.com/SolverForge/solverforge-studio/commit/924c2b9fec80221c875907621e19f653bdea579d))
* **studio:** color route stops by vehicle and round the route lines ([38b195f](https://github.com/SolverForge/solverforge-studio/commit/38b195f84bb9e678c2d49f403e7381ad91ed1466))
* **studio:** construct plan selectors at request time and expose offline maps ([5f4dad9](https://github.com/SolverForge/solverforge-studio/commit/5f4dad913a0b69ad6263d6c57527bbf6c363c738))
* **studio:** identify the source of plan inspection errors ([c8b37b6](https://github.com/SolverForge/solverforge-studio/commit/c8b37b6b7fd1b53b1b7f61e984678bccd90e37fa))
* **studio:** keep chat delivery, project snapshots and formulation reviews in sync ([4de6033](https://github.com/SolverForge/solverforge-studio/commit/4de6033964f8c8731e77892018697f2f5c12822e))
* **studio:** keep compiled interface text readable on Windows ([cf9aec4](https://github.com/SolverForge/solverforge-studio/commit/cf9aec4244cb412b27f03b9ebf91c84c8a4a8ed4))
* **studio:** keep map controls and cleanup confirmation in keyboard view ([4100939](https://github.com/SolverForge/solverforge-studio/commit/4100939f6976ca56baf1a49a7e3745fa34eb72e1))
* **studio:** keep problem actions visible and identify runs by dataset and time ([432745f](https://github.com/SolverForge/solverforge-studio/commit/432745f17f01adb6ad377e172e0034e11f73fd34))
* **studio:** remove the superseded chat workspace callback ([e295100](https://github.com/SolverForge/solverforge-studio/commit/e2951003042bd6c5b0e2621c4258050e8842b864))
* **studio:** show the product name once beside the brand ([52c6abc](https://github.com/SolverForge/solverforge-studio/commit/52c6abcd3687bf7868b0582056bac00b48819979))
* **tables:** keep every shown column inside a narrow window ([22892e0](https://github.com/SolverForge/solverforge-studio/commit/22892e04a10df48afc5d00383cc58efc401157b2))
* **tables:** mark rows with Ctrl and a click on the shipped Qt ([b258db9](https://github.com/SolverForge/solverforge-studio/commit/b258db903ce59be1a65e1b1879d101343e722bba))
* **tables:** reach every list from its search box ([c0cd8a9](https://github.com/SolverForge/solverforge-studio/commit/c0cd8a9da0521538258b7f4e6ec18de17f51f6b1))
* **trends:** show the recorded input and scoring basis for each point ([441b828](https://github.com/SolverForge/solverforge-studio/commit/441b828c10c24994619026cb403a6fa936635318))


### Performance Improvements

* **runs:** keep a long history quick to open and search ([d90c383](https://github.com/SolverForge/solverforge-studio/commit/d90c383fd249588a85bfdfb5be703b045eb9a2c6))
* **runs:** list thousands of runs without reading their matches ([11447c4](https://github.com/SolverForge/solverforge-studio/commit/11447c45d9eec258fa1ca37f727458290b08fae4))


### Code Refactoring

* **runs:** start every run from the Runs table ([752f72a](https://github.com/SolverForge/solverforge-studio/commit/752f72a443bd392f83553a83421065c5c3e2ae0a))


### Documentation

* **agents:** record where work can start ([a1cd394](https://github.com/SolverForge/solverforge-studio/commit/a1cd39435d6386b0e09ed405acf6f9da6f1d9107))
* describe Problem ownership, filing, profile preference and Trace ([0099f40](https://github.com/SolverForge/solverforge-studio/commit/0099f40ebf04a8f0937a15120d20eddeed289ae7))
* open the van loading sample through Search ([186fe75](https://github.com/SolverForge/solverforge-studio/commit/186fe75a65e45db9cca14e5183d667e7f3f811ef)), references [#295](https://github.com/SolverForge/solverforge-studio/issues/295)
* **plans:** show the current screens ([b459379](https://github.com/SolverForge/solverforge-studio/commit/b4593790a65842ad61047d420912bc125c7d8441))
* **readme:** embed the Studio explainer film ([fbeffd7](https://github.com/SolverForge/solverforge-studio/commit/fbeffd7bc1dddb9c3a2ad866f0a27cf578d2530e))
* **readme:** show checks for the tip of master ([3e70f13](https://github.com/SolverForge/solverforge-studio/commit/3e70f131e23d8defb4310b09da09f85b5e983d67))
* **readme:** show the current interface on Windows ([2f6b58a](https://github.com/SolverForge/solverforge-studio/commit/2f6b58a964d38065f05d17aec6438fb62145b1c9))
* **service:** describe formulation results and run drafts ([dafd66b](https://github.com/SolverForge/solverforge-studio/commit/dafd66bd3eb1179e709801fe163005ad5b19cb44))
* **studio:** distinguish problem identity from working directories ([c13d67a](https://github.com/SolverForge/solverforge-studio/commit/c13d67a91c6e1c85101ef298527a862651a2ff33))
* **studio:** show the colored stops in the route screenshots ([5658602](https://github.com/SolverForge/solverforge-studio/commit/565860294731f8f33219e2e5608b745d0cfd4c18))
* **studio:** show the current interface in the guides ([afbaec1](https://github.com/SolverForge/solverforge-studio/commit/afbaec1ab1606b81ef783f1410a0c87916598349))


## [0.2.3](https://github.com/SolverForge/solverforge-studio/compare/v0.2.2...v0.2.3) (2026-12-23)


### Features

* **cli:** allow catalog work without a directory ([9a51349](https://github.com/SolverForge/solverforge-studio/commit/9a5134945c8666675e110706d0b34dabf360a421))
* **service:** give every run, experiment and formulation one owning Problem ([a43050d](https://github.com/SolverForge/solverforge-studio/commit/a43050df42c173366615e541558b8a5b6e995a20))
* **service:** give problems versioned definitions and shared references ([48069d5](https://github.com/SolverForge/solverforge-studio/commit/48069d5fdb42d2ae850547e06cf1bb0e0a18360a))
* **service:** keep a Problem on the exact profile version it chose ([f7be26e](https://github.com/SolverForge/solverforge-studio/commit/f7be26e446565c702823cb2ad3ddc0aff87ea24f))
* **service:** let a Problem prefer one of a shared model's profiles ([854c2f0](https://github.com/SolverForge/solverforge-studio/commit/854c2f0b67219b1b1c2ea1c71a94f0ffaba078e5))
* **service:** name what a Problem and a run used ([01424b1](https://github.com/SolverForge/solverforge-studio/commit/01424b118b188b15630aa65d53ac5727d8bb2a8c))
* **service:** open every recorded version of a formulation from stored content ([fae3ba1](https://github.com/SolverForge/solverforge-studio/commit/fae3ba161db3cdadcc1f83085bc2c40c9931f578))
* **service:** pin explicit problem revisions when admitting work ([b6f8dd3](https://github.com/SolverForge/solverforge-studio/commit/b6f8dd306fb51e9b6399834f48df9dd4a6bc67b1))
* **service:** reference verified reports and manage offline road storage ([1729f69](https://github.com/SolverForge/solverforge-studio/commit/1729f6999e48a4ffc8791fb51e70c00890296fc4))
* **service:** select session directories separately from file snapshots ([5e464ed](https://github.com/SolverForge/solverforge-studio/commit/5e464ed8e1b903a97785c6c703b90beb1e0d3201))
* **studio:** browse problems without changing global catalog or chat scope ([7985dc9](https://github.com/SolverForge/solverforge-studio/commit/7985dc97973652b0aae3f588173b31e4e08d9115))
* **studio:** make a Problem the place its work lives ([9478cc6](https://github.com/SolverForge/solverforge-studio/commit/9478cc62d54b782d69500c06f0479e029bc47a19))


### Bug Fixes

* **build:** locate Qt host tools and pass Qt 6.12 QML checks on Omarchy ([940ca26](https://github.com/SolverForge/solverforge-studio/commit/940ca269574d7feadc0745674399a39a0d89aae8))
* **chat:** preserve block identity when the streamed reply grows ([7a68ae4](https://github.com/SolverForge/solverforge-studio/commit/7a68ae4fa29f240bd9668b35058cb6d80a0a5322))
* **chat:** show a waiting prompt once and promote it by admission ID ([fafa0d4](https://github.com/SolverForge/solverforge-studio/commit/fafa0d42d3340583ba394e5742f6ee44b7b80a38))
* **ci:** reap both children of the installed launch check ([2a76b20](https://github.com/SolverForge/solverforge-studio/commit/2a76b2053c7a161543bdb6b6849747e1b456497c))
* **ci:** supply the offscreen Qt platform with the Windows driver ([f9eedcd](https://github.com/SolverForge/solverforge-studio/commit/f9eedcd71e80139eff90dd224a0b2ffc5d4b9584))
* **ci:** wait for service readiness without inferring the pipe from Bash ([e080b97](https://github.com/SolverForge/solverforge-studio/commit/e080b979ba1e0b58d60c9a0d2a8a5a0b4a68eed1))
* **cli:** emit required arrays even for optional-only tools ([6493eb8](https://github.com/SolverForge/solverforge-studio/commit/6493eb8be01b36634621ea42723ee6626ffe0cb9))
* **cli:** resolve directory requirements before editing the input schema ([28cbadc](https://github.com/SolverForge/solverforge-studio/commit/28cbadc2d59ce55b606a1236259dada936c54134))
* **maps:** isolate offline checks and protect retained networks across restart ([3fabfec](https://github.com/SolverForge/solverforge-studio/commit/3fabfec4322f99a8e18c96c6ffbf3038eab7d73d))
* **packaging:** support unified and split Qt Wayland plugins ([5d1bcd8](https://github.com/SolverForge/solverforge-studio/commit/5d1bcd8d588e97b3b7767132418559daa3a3cab3))
* **release:** check out Forgejo candidates with Git Bash and match dispatch events ([4cc55df](https://github.com/SolverForge/solverforge-studio/commit/4cc55df3a0821766ff5952a304e2b8b6234b4cce))
* **release:** parse linked csemver headings and verify the Linux and Windows package set ([3d318b5](https://github.com/SolverForge/solverforge-studio/commit/3d318b578c70499d82c12eacc7c537d275bc99d2))
* **service:** keep parallel runs from losing the plan behind a score ([70b601a](https://github.com/SolverForge/solverforge-studio/commit/70b601ac71939fb383cb9085b60ea28caa76b905))
* **service:** omit analysis from list reads and preserve engine failure details ([cf0ca49](https://github.com/SolverForge/solverforge-studio/commit/cf0ca49227a57f69589cc080da2ab68125457367))
* **studio:** color route stops by vehicle and round the route lines ([38b195f](https://github.com/SolverForge/solverforge-studio/commit/38b195f84bb9e678c2d49f403e7381ad91ed1466))
* **studio:** construct plan selectors at request time and expose offline maps ([5f4dad9](https://github.com/SolverForge/solverforge-studio/commit/5f4dad913a0b69ad6263d6c57527bbf6c363c738))
* **studio:** identify the source of plan inspection errors ([c8b37b6](https://github.com/SolverForge/solverforge-studio/commit/c8b37b6b7fd1b53b1b7f61e984678bccd90e37fa))
* **studio:** keep chat delivery, project snapshots and formulation reviews in sync ([4de6033](https://github.com/SolverForge/solverforge-studio/commit/4de6033964f8c8731e77892018697f2f5c12822e))
* **studio:** keep compiled interface text readable on Windows ([cf9aec4](https://github.com/SolverForge/solverforge-studio/commit/cf9aec4244cb412b27f03b9ebf91c84c8a4a8ed4))
* **studio:** keep map controls and cleanup confirmation in keyboard view ([4100939](https://github.com/SolverForge/solverforge-studio/commit/4100939f6976ca56baf1a49a7e3745fa34eb72e1))
* **studio:** keep problem actions visible and identify runs by dataset and time ([432745f](https://github.com/SolverForge/solverforge-studio/commit/432745f17f01adb6ad377e172e0034e11f73fd34))
* **studio:** remove the superseded chat workspace callback ([e295100](https://github.com/SolverForge/solverforge-studio/commit/e2951003042bd6c5b0e2621c4258050e8842b864))
* **studio:** show the product name once beside the brand ([52c6abc](https://github.com/SolverForge/solverforge-studio/commit/52c6abcd3687bf7868b0582056bac00b48819979))


### Documentation

* describe Problem ownership, filing, profile preference and Trace ([0099f40](https://github.com/SolverForge/solverforge-studio/commit/0099f40ebf04a8f0937a15120d20eddeed289ae7))
* open the van loading sample through Search ([186fe75](https://github.com/SolverForge/solverforge-studio/commit/186fe75a65e45db9cca14e5183d667e7f3f811ef)), references [#295](https://github.com/SolverForge/solverforge-studio/issues/295)
* **readme:** embed the Studio explainer film ([fbeffd7](https://github.com/SolverForge/solverforge-studio/commit/fbeffd7bc1dddb9c3a2ad866f0a27cf578d2530e))
* **readme:** show checks for the tip of master ([3e70f13](https://github.com/SolverForge/solverforge-studio/commit/3e70f131e23d8defb4310b09da09f85b5e983d67))
* **readme:** show the current interface on Windows ([2f6b58a](https://github.com/SolverForge/solverforge-studio/commit/2f6b58a964d38065f05d17aec6438fb62145b1c9))
* **studio:** distinguish problem identity from working directories ([c13d67a](https://github.com/SolverForge/solverforge-studio/commit/c13d67a91c6e1c85101ef298527a862651a2ff33))
* **studio:** show the colored stops in the route screenshots ([5658602](https://github.com/SolverForge/solverforge-studio/commit/565860294731f8f33219e2e5608b745d0cfd4c18))
* **studio:** show the current interface in the guides ([afbaec1](https://github.com/SolverForge/solverforge-studio/commit/afbaec1ab1606b81ef783f1410a0c87916598349))


## [0.2.2](https://github.com/SolverForge/solverforge-studio/compare/v0.2.1...v0.2.2) (2026-12-22)


### Bug Fixes

* **export:** compare manifest entries as native paths ([8f85144](https://github.com/SolverForge/solverforge-studio/commit/8f8514484b8aae7c8216c9f3c720dfb8e2430d71))
* **export:** ship the declared plan view with exported optimizers ([74a04b8](https://github.com/SolverForge/solverforge-studio/commit/74a04b8df29bff9fb56a9a4e1bb79daab7fe651c))


## [0.2.1](https://github.com/SolverForge/solverforge-studio/compare/v0.2.0...v0.2.1) (2026-12-22)


### Features

* **agent:** tell the modeling agent how a plan gets drawn ([cd08f53](https://github.com/SolverForge/solverforge-studio/commit/cd08f53a46a950814e9ba75aa81f0db1fd32fb63))
* **engine:** draw declared plans as routes and timelines ([d69088e](https://github.com/SolverForge/solverforge-studio/commit/d69088e79facaea3441c5bc464a177e3e4580fe7))
* **service:** draw custom models from their declared semantics ([d909686](https://github.com/SolverForge/solverforge-studio/commit/d909686eacf11419ba2566aefbaf6d075ce55fe3))
* **studio:** redraw a rebuilt model and mark late stops ([bd7caa0](https://github.com/SolverForge/solverforge-studio/commit/bd7caa0678d9fba27d4ea2275479fb85704c08bd))


### Bug Fixes

* **service:** report a build that finishes between two watches ([e1f2d0f](https://github.com/SolverForge/solverforge-studio/commit/e1f2d0f2579e5f3d48978cd9823bdb7be1beef27))


### Documentation

* **studio:** explain how a registered model's plan is drawn ([65169a9](https://github.com/SolverForge/solverforge-studio/commit/65169a9fba1270d6479aa4af5ceda1b3f6ed2352))


## 0.2.0 (2026-12-21)


### Features

* HiGHS worker, independent judge, decision mapping, scenario A seed (S02) bc26728
* **agent:** Hermes gateway client over the public attach contract cae9678
* **agent:** authenticate address-based Hermes connections with native credentials 60b42bf
* **agent:** change approval mode on the connected Hermes profile d30b0c8
* **agent:** keep verified gateway tokens in memory unless explicitly remembered 17ca5a4
* **agent:** stage images on the session owner and exercise fenced history mutations 3793b19
* **agent:** supervise persistent Pi RPC sessions and Pi-owned key login 970ff65
* **agent:** verify the running gateway owner on reconnect 4a3b6c8, references #5
* app ↔ service IPC handshake, verified in Lumen (S01) d7bda3a
* **chat:** run independent Pi conversations alongside Hermes 8b8ead2
* **check:** replay the saved overload against both sample builds 48bd42c
* **engine:** adopt the engine as Studio source and remove every predecessor trace 2371a39, references #1
* **engine:** decide road gaps where the route is drawn 2570bfb, references #1
* **engine:** measure first feasible search result and improving moves 08a57dd, references #2
* **experiments:** accept pinned versions from the budget preview d7824de, references #2
* **experiments:** bind findings to the reviewed runs and conditions 2b1227a, references #2
* **experiments:** compare registered variants on parent datasets e9bf3c7, references #2
* **experiments:** compare retained builds under one pinned judge 75fe76b, references #2
* **experiments:** export the reviewed comparison as Markdown 593023a, references #2
* **experiments:** expose held-out labels and usage before the final run 8818c89, references #2
* **experiments:** inspect a run or replay a saved search point 769982a, references #2
* **experiments:** judge mapped plans against the saved formulation c1de77c, references #2
* **experiments:** mark first feasibility on the search timeline 509eb50, references #2
* **experiments:** persist model, build and profile for each column aa7e7c8, references #2
* **experiments:** review and export reports from the results screen 0f4a6be, references #2
* **experiments:** show paired differences and spread per dataset d7877bd, references #2
* **experiments:** show search measurements for each repeat 2ca3bfc, references #2
* **export:** include versioned schemas, model mapping and plan checks bf8f8e2
* **investigation:** recheck imported plans and retain mapped results 7e01beb
* **keyboard:** match Hermes Desktop shortcuts for chat and navigation 7cad37d
* **linux:** install routing workers with their matching Studio build c928ab6
* **map:** preserve street context in Mono and Synthwave 184e9f4, references #1
* **mcp:** expose revision-bound investigation controls 5ff112d
* native app shell running under Lumen (S01 partial) bc273bf
* **packaging:** install Studio in the Linux application menu a1f17d6
* **project:** compare paired costs without dropping censored trials 70143f5
* **project:** preserve unknown durations in paired comparisons 8f5b2b0
* reproduce capacity case and generate Workbench parity ledger (S00) 0ca72bc
* **routing:** verify route recombination and scope HiGHS bounds 6e6a479
* **runs:** show phase timings and selector outcomes in a search table e04843c, references #1
* **sample:** replay saved crate assignments in the exported optimizer 25dee2c
* service layer — dispatch with idempotency, journal, artifact store (S01) 1999d7a
* **service:** Workbench runs report like Workbench runs d70be12
* **service:** Workbench runs through the vendored engine (S04) e37688f
* **service:** bind changed LP decisions and row activities to transfer previews 0b4c3df
* **service:** bind one-hot decisions to verified formulation snapshots 63cef30
* **service:** bind practitioner export declarations to formulation snapshots 0f082f9
* **service:** bind stdio tools to revocable dataset grants 37a8bf3
* **service:** check SolverForge runs against the original formulation bcf426f
* **service:** check oriented placements against rack bounds and each other 2afe1c5
* **service:** compare saved mathematical assignments across source versions b2c3ffe
* **service:** cross-platform IPC — Windows named pipe with peer checks d6f8a63
* **service:** dataset tables and settings by source for the editors f54dc1f
* **service:** datasets, profiles and custom models, ported ea656f3
* **service:** disclose road downloads before any network access c570e74
* **service:** evaluate mapped mathematical assignments in registered SolverForge models 7047ecb
* **service:** evaluates answer in their command; the catalog carries cards cd5d8ba
* **service:** explain and compare answer from the runs' analysis 8ecac34
* **service:** export a standalone dispatch optimizer and checker 12a12ad
* **service:** export frozen studies and their execution journals 9dbdf02, references #2
* **service:** import previous work from the Workbench plugin 20faec5
* **service:** index experiments and artifacts across projects f61544c
* **service:** inspect plans, track reassignments and apply ranked placements ebd309d
* **service:** keep each Studio session's title for the list f7f6f27
* **service:** keep the user's solving and network settings f588ee2
* **service:** layer and check Workbench settings like upstream cca80d2
* **service:** link SolverForge entities to selected source columns c136793
* **service:** list Studio sessions independently of project selection 3f02d07
* **service:** list projects and custom models newest first 6286ef5
* **service:** list recent SolverForge solves with mapped datasets 7fa968d
* **service:** page through verified LP and MPS snapshot text a01e007
* **service:** preserve and replay verified formulation regressions 7528d1f
* **service:** preserve and reproduce SolverForge feasibility disagreements ec2a759
* **service:** prioritized Workbench solve queue d3d3698
* **service:** project conversations bound to gateway sessions 53848ea
* **service:** queue experiment matrices and compare plans under frozen profiles 78c5589
* **service:** recount reviewed resource loads independently of formulation rows cd55c1c
* **service:** rename a project without moving its folder 96564a1
* **service:** replace the Studio MCP server with one-shot terminal commands aaebb7a, references #10
* **service:** reproduce load failures with only the implicated records 8cb1eb7
* **service:** resolve plugin run links to the imported run 969d1fa
* **service:** retire comparison journals after verified export 0a05385, references #2
* **service:** run frozen study matrices with recoverable Linux workers 546c522
* **service:** scope agent transfers to a reviewed load revision 297475f
* **service:** scope session bindings and model metadata to a harness 2b4e005
* **service:** share the Workbench catalog with agents behind confirmations a305b29
* **service:** snapshot project folders with journal replay and a build identity b3d1df8
* **solvers:** generated dispatch model and pinned HiGHS bindings (S02) 2014a20
* **storage:** guard service replacement and persist project provenance bc5f304
* **studio:** Serio falls under a graphite veil, the rail as frosted glass 540b9c0
* **studio:** Workbench models, runs and road disclosure in the desktop d04ff57
* **studio:** a command palette over everything (Ctrl+K) fcc9021
* **studio:** a queue panel for the input a Stop held 660d075
* **studio:** add the record-and-instrument foundations ca66ce5
* **studio:** advertise the custom host target before model creation f0a6782
* **studio:** an activity chip and every run in one searchable list 9bfc05e
* **studio:** answer questions, run skills, stop turns and rename sessions 0c87fa5
* **studio:** archive past comparisons on database upgrade 8b3c6d0, references #2
* **studio:** attach to explicitly selected Hermes hosts over verified OpenSSH 79ed384
* **studio:** attachments, multi-select answers and automatic reconnection 4a3fb44
* **studio:** bundled type stack, SolverForge brand and theme components 5955b14
* **studio:** carry the shared instruments through catalog, analysis and conversation 34f3bf5
* **studio:** center formulation analysis on an interactive coefficient matrix 45f5bb8
* **studio:** center the compact chat HUD and animate active session edges 05a5ab1
* **studio:** check SolverForge runs and inspect constraint scores in the formulation workspace 0370e87
* **studio:** check forbidden pairs independently of load and physical fit 3e8503f
* **studio:** check mapped decisions and expose reviewed repairs through project tools 2316f7c, references #5 #8
* **studio:** choose what agents see and answer their requests 9e4a620
* **studio:** compare experiments in an interactive version and dataset grid dc95bc8, references #2
* **studio:** compose the formulation workspace around the assignment 9719e6a
* **studio:** compose the screens as records and instruments 0c8f4ac
* **studio:** conversation pane on the Hermes gateway aa52789
* **studio:** create and inspect experiments from global history a462754
* **studio:** datasets, profiles, registration and import in the Models view a543a1e
* **studio:** dispatch investigation — inspect, preview, apply, discard (S03) e4f76a9
* **studio:** draw every stock control in Studio's own style 5c3d166
* **studio:** draw runs Hermes names in a reply as run cards 73d6340
* **studio:** edit, regenerate, rewind and branch conversations with isolated drafts 54ce683
* **studio:** explain and compare runs in the Models view d7a163b
* **studio:** expose diagnostic budgets and distinguish limited incumbents 1e892bc
* **studio:** filter a board's items with the desktop search a34a439
* **studio:** float chat over the workspace and switch sessions from one sidebar bd3a2d9
* **studio:** follow live SolverForge plans in the inspector c367e30
* **studio:** fuzzy search as Workbench searches f491f62
* **studio:** grant dataset access and register local Hermes separately aabf4bc
* **studio:** identify score levels consistently across views 53f88a3
* **studio:** inspect and revise plans alongside project conversations 36165e5
* **studio:** inspect changed rows before and after applying a transfer 931a79e
* **studio:** inspect counted loads in a shared 3D schematic b899c06
* **studio:** inspect export provenance and surface input drift a259a53
* **studio:** inspect loads and replay capacity failures 2662278
* **studio:** inspect mapped decisions and complete business choices eaa5f3b
* **studio:** inspect mapped physical boxes and replay placement conflicts 63b1c81
* **studio:** inspect plans with route, timeline, fill, replan and changes views 6988880
* **studio:** inspect project formulations and test fixed decisions 1e3a59b
* **studio:** inspect reduced load conflicts alongside the original matrix 66c6b8c
* **studio:** inspect saved plans on a multilevel convergence plot 40100c3
* **studio:** inspect stops on four georeferenced route maps dd4f261
* **studio:** inspect verified artifacts from history 0d27e87
* **studio:** integrate evidence and editing into the main workspace 59c8685
* **studio:** interface and text size sliders in Settings fde5c12
* **studio:** keep Studio conversations in the lower sidebar 30dc8cb
* **studio:** keep several projects open and list sessions newest first 5ddeae1
* **studio:** keep the selected visit when switching between map and timeline 653b021
* **studio:** link decisions and matrix selections to original source lines 89a2216
* **studio:** link load tables and spatial picks to mapped decisions e333aad
* **studio:** list projects and resume opted-in Hermes sessions 7ffe3ac
* **studio:** navigate all six catalogs from the keyboard 4f1e47f
* **studio:** navigate from numerical diagnostics to source rows and variables b37138d
* **studio:** one Settings destination with every preference and rebindable keys a25a61e
* **studio:** one rail, collapsible to its icons a9bfe3f
* **studio:** open a run beside the chat, under Studio's own names 5325ebf
* **studio:** pick and find sessions by harness icon adb9141
* **studio:** pick the session model from the composer bar ab4cba6
* **studio:** prepare Pi and Hermes for modeling without changing user profiles 86eb70d
* **studio:** rank experiments with the palette matcher c82f1c7
* **studio:** read the formulation, load and chat as instruments 610b7f2
* **studio:** refine the screens around keys, records and readings e82689a
* **studio:** render the cached road network and serve visible map tiles 89e8aed
* **studio:** replace SSH sessions with address-based Hermes sign-in 1e71a01
* **studio:** replace project management screens with direct fuzzy actions 1c144e5
* **studio:** retain run-bound snapshots for trajectory inspection 76425e6
* **studio:** review agent transfers from project chat 4926a1d
* **studio:** route text typed during a turn like the Hermes desktop composer 743716b
* **studio:** save and reopen formulation regressions c391322
* **studio:** save disagreements and replay them with SolverForge 204a855
* **studio:** search the model, dataset and run lists and answer the page keys d737002
* **studio:** select Hermes approvals from the status bar and Connections 5616426
* **studio:** select pinned optimizer versions in Experiments 6c15491, references #2
* **studio:** show bicycle and foot road downloads in the disclosure 86e4ecc
* **studio:** show the impact of source changes on saved checks 001f55a
* **studio:** show tool calls and reasoning in the conversation 475c8af
* **studio:** slide changed items between drawings, or swap them with reduced motion f4a686e
* **studio:** start a model from a planning brief in Models 246a180
* **studio:** test a selected constraint or pin on a diagnostic copy f097133
* **studio:** the Models catalog is a table with breadcrumbs ac7cd7e
* **studio:** trace assignment discrepancies to source rows c0685d4
* **studio:** trace individual constraint matches to the source assignment 3b5af4c
* **studio:** trace mapped assignments into live capacity gauges 98047c5
* **studio:** trace model KPI trends back to finished solves 0dd6697
* **studio:** tuck session search and filters behind Lucide icons 1648ec7
* **studio:** unify workspace headers and preserve inspection context 70e6390
* **study:** account for preparation before admitting solver work 1119a81
* **study:** build reviewed comparisons from native controls and installed workers 5a03727
* **study:** charge independent checks against the trial CPU budget 008d82d
* **study:** compare hybrid variants and replay checked route evidence e0faab1
* **study:** compare open trial costs in Studio and MCP 73e917f
* **study:** evaluate the frozen candidate on reserved cases e900dc7
* **study:** export a frozen same-host holdout request 58dff2a
* **study:** freeze a candidate against sealed cases before evaluation 2fb201f
* **study:** review returned routing evidence without trusting the sender 6781630
* **study:** run frozen routing requests outside the project service bc83d17
* **study:** show the remaining holdout budget after open trials 626164c
* **validation:** check a supplied assignment without optimizing it 61bf4f5
* **validation:** check external traces and imported dispatch plans a61d9c6
* **validation:** check fixed experiment decisions against the formulation 6ff4895, references #2
* **validation:** distinguish native solve limits and rejected formulations 401f321
* **validation:** identify conflicting bounds and check directional gaps beeb774
* **validation:** inspect and check revision-bound LP, MPS and quadratic models 1cc30ac
* **validation:** isolate infeasibility by releasing one pin or row 26ef1c6
* **validation:** record numerical scales and peak assignment residuals fa50232
* **validation:** reduce and replay the first failed assignment check 3e5f896
* **variants:** check search scores without replacing the measured build 1145110
* **variants:** compare fixed plans and save reduced regressions 928d096
* **variants:** identify the source, compiler and executable of each build ad5e546
* **variants:** persist proposals and record who accepted them 91e6751, references #3
* **variants:** resume drafts and build the accepted source 8aece6e, references #3
* **variants:** review source changes before creating a copy eb99bb1, references #3
* **workbench:** budget parallel comparisons and reserve held-out datasets for final runs 109f647, references #2
* **workbench:** retain custom engine identities across rebuilds 9f3c6ef, references #2
* **workbench:** share model and run operations across desktop and Hermes f1ea492
* **workbench:** vendor the pinned Workbench engine c94b655


### Bug Fixes

* **acceptance:** avoid repeating service suites during pre-release 85b86b9
* **acceptance:** exercise Hermes approval denial in a private gateway d247598
* **agent:** bind Stop and prompt answers to the execution on screen fac6a75
* **agent:** keep Studio sessions out of Hermes default history 59199f3
* **agent:** name the running turn from its submit receipt d151802
* **agent:** require a matching resolution for each prompt response 52b8611
* **agent:** stop the running turn by its execution generation 420c2bc
* **agent:** verify resumed sessions and limit SSH retries to transport failures fb73b5f
* **build:** build studio-dispatch apart from the app binaries 6e6b12e
* **build:** resolve embedded optimizer sources in the compiling checkout e5c88f2
* **build:** use the current engine for builds and custom models d22a858, references #7 #1
* **case:** find HiGHS in target/highs, not on one development host 35c2dbb
* **chat:** stop requiring a global Studio server in Hermes c2c9142, references #10
* **check:** label project chat when no decision is selected ec64b97
* **check:** show the violated limits when a plan is rejected fc5f026
* **ci:** compile the QML with Qt 6.9.3 on macOS too 3407429
* **ci:** initialize MSVC in cmd on native Forgejo runners 64fe57e
* **ci:** keep isolated Linux workers beside the pinned HiGHS build 5dc1579
* **ci:** keep the launch fixture outside hidden scratch paths bc2d130, references #2
* **ci:** run native Windows project tests on master pushes 7f0bd97
* **ci:** use Qt 6.9.3 for Linux and GitHub Windows QML compilation 6425e59
* **ci:** use Qt 6.9.3 for native Windows builds 31dd809
* **engine:** keep route gaps accurate when roads are unavailable c6c1bf4, references #1
* **experiments:** align dataset columns and separate repeat selection from navigation 2b3d16c
* **experiments:** allow parallel comparisons on small multicore hosts 47d580d
* **experiments:** derive concurrency from available CPUs and affinity 0a19104
* **experiments:** finish when the output budget cannot fit the verdict c4de6c4
* **experiments:** keep the selected run and plots in the report e24cd42
* **experiments:** make removal an explicit matrix action 29a04c5
* **experiments:** plot judged quality and display the selected repeat 1e6c70d
* **experiments:** rank matched repeats and preserve ties 4ef9826, references #2
* **export:** allow a pinned variant to ship its experiment input 75263a6
* **export:** validate a single solve request before starting the worker 2d421bd
* **highs:** avoid empty IIS status vectors on feasible relaxations abf580b
* **limits:** find the scope helper from Cargo's build-dir test binaries 01c10e6
* **linux:** bound worker helper lookup to known layouts 6854bda
* **linux:** ship desktop Qt plugins and verify files before activation d827703
* **make:** lint QML through absolute paths 9c02d44
* **map:** restore the selected project style without replaying stale reads 8696141, references #1
* **mcp:** keep parent components visible to the path guards on Windows ffd9b05
* **models:** resolve cached dependencies before contacting the registry 6ac530b
* **msi:** install the complete private runtime across SDK changes e97a39d
* **msi:** preserve versioned binaries across upgrades c0c0e3c
* **network:** use global settings for road downloads 7458991
* **package:** reject missing licenses for local dependencies 02dde3d, references #7
* **packaging:** keep the selected Qt runtime visible during staged launch 13d2a9c
* **packaging:** ship the pinned workspace for practitioner model builds 5ae0714
* **palette:** omit missing command details 5cb745a
* **roads:** serve the stock demos' roads from SolverForge, never Overpass 320073b
* **routing:** reuse solverforge-maps networks before fetching roads 64a85a8
* **service:** a connection that died before accept never ends the service f846bb8
* **service:** a solve orphaned by a dead service fails as interrupted bbe9de0
* **service:** adopt a demo dataset an earlier Workbench made fc8b90b
* **service:** avoid contending with workers when polling runs b3ca756
* **service:** enforce solve budgets on macOS instead of refusing every run 2d83c92
* **service:** keep the socket within sun_path for deep data directories 9e281fa
* **service:** launch desktop workers without console windows f92e6d0
* **service:** let the service find the user's tools and files 7336a5c
* **service:** link roster conflicts to contributing shifts 38b4748
* **service:** list an imported custom model before it is built again c840544
* **service:** measure changed routing plans on covered roads and disclose mode downloads 5ddafcd
* **service:** name a fault-seeded worker when refusing it 08e58a5
* **service:** reach dataset_table past the dataset prefix c36f931
* **service:** report schema 8 now that imports are stored ae04022
* **service:** reset solver weight overrides absent from the comparison profile 4abe2cd
* **service:** retain the original transport in conversation history 3af6824
* **service:** retire the import index without losing saved projects 6b2d694, references #1
* **service:** serialize startup across desktop and MCP clients 6bcf446
* **service:** slow commands get the time their work takes df8c49a
* **service:** surface evaluation refusals without losing history 71a576b
* **service:** the previous run follows creation order e19bb08
* **store:** upgrade databases already at schema 23 7049538, references #7 #1
* **studio:** a refused Stop undoes the stopped state it wrote 6db0cf8
* **studio:** align score symbols and traces with the web palette a11234c
* **studio:** align the matrix and tool panes with the project header 561512b
* **studio:** align the workspace header with the sidebar logo 9078ee5
* **studio:** bind approval and clarification replies to the displayed request 2ad811b
* **studio:** bind replanning choices to the inspected plan dc534c5
* **studio:** bind staged dataset edits to the displayed plan 0982612
* **studio:** break route geometry at failed road legs 189bdd7, references #1
* **studio:** collapse the sidebar with Ctrl+S c79a91d
* **studio:** direct blocked route downloads to network settings 9f0e445
* **studio:** distinguish score levels from penalties 1732903
* **studio:** distinguish terminal submissions from desktop actions a7f978e
* **studio:** drop stale editor replies and object placeholders 76e32c2
* **studio:** expand the chat HUD upward above the status bar 3dca4de
* **studio:** follow externally queued jobs in Runs 3f7405d
* **studio:** keep schedule spans out of the Qt 6.9.3 AOT marking stall 79ef76c
* **studio:** keep the formulation inspector usable at minimum window size bbf0905
* **studio:** keep the last drawing on screen while the next loads 1ff0746
* **studio:** keep the page surface while a catalog page loads 7f4a4a3
* **studio:** leave untouched nested fields out of dataset patches ce27203
* **studio:** load the gateway model catalog instead of usage data c1d913d
* **studio:** no window icon in a Wayland client-side title bar e725170
* **studio:** open the palette with Ctrl+P, as Hermes does cb4353f
* **studio:** open the requested catalog from every sidebar entry 8d67d33
* **studio:** reconcile lost prompt replies against resumed admissions 8253847
* **studio:** reopen saved chats on their original gateway 69c407f
* **studio:** replace workflow narration with controls and readings d4ea615
* **studio:** reserve space for matrix rows before sizing the console 0ab88b0
* **studio:** retain route selection across timeline and plan refresh e617468
* **studio:** retain unconfirmed sends across reconnect and restart without replay a4313bf
* **studio:** return to history on repeat sidebar activation f66ba40
* **studio:** scope solve limits and priority to the next run b0c97d8
* **studio:** scroll overflowing pages and follow keyboard focus 81d6532
* **studio:** separate road paths from visits and filter shifts by day b1982ff
* **studio:** show run times as dates, not Unix seconds f0c046a
* **studio:** switch models through the canonical session mutation a3623c7
* **studio:** track assignment changes within each planning variable 9d60e7f
* **studio:** use native file paths across model and data dialogs 3ab548e
* **studio:** use the shared corner radius for minimized chat and switches b6f7f8b
* **studio:** wait for both plans before showing delay changes 5613475
* **study:** close unaffordable batches and retain partial results 08abb4e
* **study:** disqualify holdouts already available in Studio 347af0d
* **study:** keep each solver and judge within one address space 9feef2b
* **study:** keep worker threads on the reserved CPU 2901ba7
* **study:** preview full reservations at the watchdog limit 6e1b52a
* **study:** reserve disk for SQLite receipts and rollback 09a9b8f
* **study:** share the payload limit across staged files and results 85aba76
* **validation:** drop the hand-rolled candidate scorer; keep only the independent judge 32fdaa8
* **validation:** judge the request without waiting for the control pipe to close 96b8ac1
* **variants:** reject changed sources before queuing solves or comparisons 073923a, references #3
* **volume:** render the complete crate stack in bounded batches 0200af8
* **windows:** include dependency and Qt notices and verify installed files 4d7cf0a
* **windows:** resolve the MSVC linker before Git Bash utilities d321636
* **windows:** use Qt raster rendering on display-only adapters 9820491
* **workbench:** advertise the CLI compatible with the pinned host 7e638bf
* **workbench:** drain solve output while the database writer is busy 9743a40
* **workbench:** write untyped dataset cells in words f5e1f23


### Performance Improvements

* **studio:** render Fill rankings only near the viewport 0f0ea7a
* **studio:** reuse checked geometry on unchanged plan refresh 0d3a187
* **volume:** composite only the projected load on software renderers acb25cc


### Code Refactoring

* move fuzzy search into studio-project 43f7ddd
* **sample:** keep the export kit with the van-loading project a61b325, references #8
* **service:** retire the routing-only comparison runner and tools ca94f8c, references #2
* **studio:** let Hermes control agent access to the project tools 6a7eed1
* **studio:** make Experiments the sole comparison workflow bd1f1ec, references #2
* **studio:** text and rule components shared across views 2aead8f
* **study:** leave agent budgets and isolation to Hermes 6b5ae87
* **validation:** remove the route benchmark and optional workers d1b3058, references #2


### Documentation

* README with hero art and screenshots, WIREFRAME API map, AGENTS 1238bb2
* **agent:** bind permissions and history to the owning harness d3dd920
* **agents:** record the verbatim-path escape pitfall 56b390b
* architecture diagram, citation dropped ca459b8
* **chat:** use the existing Hermes workspace tools 7bb50ba
* drop the condescending framing f09f50e
* **install:** distinguish source builds from tagged distributions ff5c671
* **investigation:** show how to replay external solver decisions 98644bc
* lead with Studio and keep two Windows screens 1c0a8e7
* make the case instead of gesturing at it 6cbbf98
* **parity:** S04 evidence for the twelve Workbench run operations e98ea72
* **parity:** S05 evidence for the datasets, profiles and custom models af430a9
* **parity:** S06 evidence for changes, edits, fill and fill_apply 5bba54f
* **parity:** S06 evidence for plan views, desktop behavior and freezing f573b5f
* **parity:** bind experiment evidence to the native and agent tests 60b1bc1
* **parity:** close the S06 roads re-measure item on the solve row bbffe3f
* **parity:** link Workbench operations to acceptance evidence 88588a9
* **parity:** link queue behavior to native recovery evidence e66bd6d
* **parity:** point agent routes at the tested Hermes project connection c975945
* **parity:** record native and agent trends evidence 4cf0184
* **parity:** record the agent route for every ported Workbench operation c7a37db
* **parity:** record the eight exercised Studio MCP routes bfd09c2
* **plan:** one Settings destination with every preference and configurable keys 9d74f44
* **readme:** lead with what people do in Studio 3595e8d
* show how to check, compare and export a plan in the installed app 1b4ef6a
* **studio:** bring the public API map and the architecture diagram up to date 1fcec28, references #7
* **studio:** define acceptance through practitioner workflows b7e1bbc
* **studio:** describe road cache ownership and standalone solve requests 4dab28a
* **studio:** document exact operation names and engine contracts 915c8e0, references #7 #1
* **studio:** explain Pi setup and concurrent sessions 9df7ccd
* **studio:** explain how to check a SolverForge plan against an existing formulation e36af23
* **studio:** explain how to check a SolverForge plan against an existing formulation 61a1c58
* **studio:** follow one comparison from version choice to report 1c1e5bc, references #2
* **studio:** keep non-release work moving while CI runs 599e4ef
* **studio:** name the four map styles and put them in #1 c7136c6
* **studio:** note the displayless qmltest workaround and settle formatting bbf713e, references #7
* **studio:** record the record-and-instrument direction 73148b3
* **studio:** require the visual direction throughout every workflow 58e8820
* **studio:** reset the plan around the practitioner's own loop 98febde, references #7 #1 #5 #8 #2 #3 #6
* **studio:** restore the mascot and CI badge under the title 73a6077
* **studio:** retire the completed plan and work guide ecdd26e
* **studio:** scope project tools to Studio chats before qualification 6fcace1, references #10
* **studio:** show how to check and export a specialized optimizer 57ea893
* **studio:** show how to revisit a saved roster during search 2b71093
* **studio:** walk through live rosters, delivery routes and custom models ceafa16
