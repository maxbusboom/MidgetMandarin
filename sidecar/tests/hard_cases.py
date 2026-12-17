"""Hard segmentation + part-of-speech cases for the word splitter.

Written before any neural splitter was run on them, and not to be edited to
suit a splitter's output: change a case only if its expected answer is wrong
as Chinese, and say so in changes.md.

Each case checks only what is unambiguous, so splitters that follow different
(valid) granularity standards are not penalised:

  words      spans that must come out as tokens. A plain string must be one
             token; a tuple lists acceptable splits, tokens separated by "|"
             ("长江大桥", "长江|大桥"). The span is found by its first
             occurrence in the text unless written as (span, occurrence, ...)
             — see _parse_word in run_hard_cases.py.
  not_words  strings that must never come out as a single token (the wrong
             reading: 市长 in 南京市长江大桥).
  pos        span -> allowed categories; every token inside the span must
             have one of them. Categories are the reader's colour buckets:
             n noun, v verb, a adjective, d adverb, r pronoun, m number /
             measure, p preposition, c conjunction, u particle, i idiom.

Every case is also checked for the splitter's contract: the tokens must
join back into exactly the input text.
"""

from dataclasses import dataclass, field


@dataclass
class Case:
    id: str
    group: str
    text: str
    words: list = field(default_factory=list)
    not_words: list = field(default_factory=list)
    pos: dict = field(default_factory=dict)
    note: str = ""


_LONG_PARAGRAPH = (
    "近年来，随着测序技术的快速发展，研究人员得以在单细胞水平上观察基因表达的变化。"
    "在一项针对两千余名志愿者的前瞻性队列研究中，研究团队连续十年追踪了受试者的饮食习惯、"
    "睡眠时长以及体力活动水平，并定期采集血液样本用于代谢组学分析。结果显示，"
    "长期缺乏睡眠的受试者体内炎症标志物的浓度明显高于对照组，且这种差异在调整年龄、"
    "性别和体重指数之后依然存在。研究者进一步指出，炎症反应与心血管疾病、二型糖尿病"
    "以及某些神经系统疾病之间存在复杂的联系，但其中的因果关系尚未完全阐明。为了验证这一假设，"
    "团队在小鼠模型中进行了补充实验：他们通过人为干扰小鼠的昼夜节律，观察到肝脏中多种代谢酶的"
    "活性发生了显著改变，同时肠道菌群的组成也出现了紊乱。值得注意的是，当研究人员恢复小鼠的"
    "正常作息之后，大部分指标在数周内逐渐回到基线水平，这提示睡眠剥夺造成的部分损伤可能是可逆的。"
    "然而，也有学者对该研究的方法提出了质疑，认为问卷调查所获得的睡眠数据存在回忆偏倚，"
    "而且受试者主要来自城市地区，样本的代表性有限。对此，作者回应称，他们已在后续研究中引入"
    "可穿戴设备来客观记录睡眠，并计划将研究对象扩大到农村人口。总体而言，这项工作为理解睡眠与"
    "慢性疾病之间的关系提供了新的证据，也为制定公共卫生政策提供了参考。"
    "在讨论部分，作者还比较了不同国家的同类研究，发现饮食结构和工作时间的差异可能部分解释了"
    "各研究结论之间的不一致。他们建议未来的研究采用统一的测量标准，以便于开展跨国比较和荟萃分析。"
    "最后，研究人员在结论中强调了线粒体功能障碍在这一过程中的潜在作用。"
)


CASES = [
    # ------------------------------------------------------------------
    # Overlapping ambiguity: two readings share characters; only context
    # (or world knowledge) picks the right one.
    Case("overlap-nanjing", "overlap", "南京市长江大桥建成于1968年。",
         words=[("南京市", "南京|市"), ("长江大桥", "长江|大桥")], not_words=["市长", "江大"]),
    Case("overlap-hechengfenzi", "overlap", "结合成分子时需要能量。",
         words=["结合", "成", "分子"], not_words=["合成", "成分"]),
    Case("overlap-yanjiusheng", "overlap", "他们正在研究生命的起源。",
         words=["研究", "生命", "起源"], not_words=["研究生"]),
    Case("overlap-queshi", "overlap", "他说的确实在理。",
         words=["的", "确实", ("在理", "在|理")], not_words=["的确", "实在"]),
    Case("overlap-heshang-no", "overlap", "已经结婚的和尚未结婚的都可以参加。",
         words=["和", "尚未"], not_words=["和尚"]),
    Case("overlap-heshang-yes", "overlap", "一个和尚挑水吃。",
         words=["和尚"], pos={"和尚": "n"}),
    Case("overlap-guohui", "overlap", "美国会通过这项法案吗？",
         words=["美国", "会"], not_words=["国会"]),
    Case("overlap-rencai", "overlap", "只有努力的人才能成功。",
         words=["人"], not_words=["人才"]),
    Case("overlap-xiaoxue", "overlap", "他从小学到大学都很努力。",
         words=["从", "小学", "大学"], not_words=["从小"]),
    Case("overlap-congxiao", "overlap", "他从小学钢琴。",
         words=["从小", "学", "钢琴"], not_words=["小学"]),
    Case("overlap-mashang-adv", "overlap", "马上下来吃饭！",
         words=["马上", "下来"], not_words=["上下"]),
    Case("overlap-mashang-horse", "overlap", "他从马上摔了下来。",
         words=["马", "上"], not_words=["马上"]),
    Case("overlap-bashou-no", "overlap", "请把手伸出来。",
         words=["把", "手"], not_words=["把手"]),
    Case("overlap-bashou-yes", "overlap", "门把手坏了。",
         words=[("门把手", "门|把手")], not_words=["门把"]),
    Case("overlap-hefu", "overlap", "他和服务员聊了一会儿。",
         words=["和", "服务员"], not_words=["和服"]),
    Case("overlap-hefu-2", "overlap", "化妆和服装都很重要。",
         words=["和", "服装"], not_words=["和服"]),
    Case("overlap-baitian", "overlap", "白天鹅在湖面上游动。",
         words=[("白天鹅", "白|天鹅"), ("游动", "游|动")], not_words=["白天", "上游"]),
    Case("overlap-minsheng", "overlap", "提高人民生活水平。",
         words=["人民", "生活"], not_words=["民生"]),
    Case("overlap-jianglai-no", "overlap", "他将来上海工作。",
         words=["将", "来", "上海"], not_words=["将来"]),
    Case("overlap-jianglai-yes", "overlap", "将来我想当医生。",
         words=["将来"]),
    Case("overlap-shiyong", "overlap", "使用户满意是我们的目标。",
         words=["使", "用户"], not_words=["使用"]),
    Case("overlap-geren-no", "overlap", "这个人很聪明。",
         words=[("这个人", "这个|人", "这|个|人")], not_words=["个人"]),
    Case("overlap-geren-yes", "overlap", "这是我个人的看法。",
         words=["个人"]),
    Case("overlap-daxuesheng", "overlap", "北京大学生物系很有名。",
         words=[("北京大学", "北京|大学"), ("生物系", "生物|系")], not_words=["大学生"]),
    Case("overlap-yanjiusuo", "overlap", "他在研究所里工作。",
         words=["研究所"]),
    Case("overlap-dique", "overlap", "这件事的确定性很低。",
         words=[("确定性", "确定|性")], not_words=["的确"]),
    Case("overlap-zhongguo", "overlap", "发展中国家的经济增长很快。",
         words=[("发展中国家", "发展中|国家", "发展|中|国家")], not_words=["中国"]),

    # ------------------------------------------------------------------
    # Part of speech decided by context (same characters, different role).
    Case("pos-de-adverbial", "pos", "他高兴地笑了。",
         words=["高兴", "地"], pos={"高兴": "a", "地": "u", "笑": "v", "了": "u"}),
    Case("pos-di-ground", "pos", "地上很脏。",
         words=[("地上", "地|上")], pos={"地上": "n", "很": "d", "脏": "a"}),
    Case("pos-de-complement", "pos", "他跑得很快。",
         pos={"他": "r", "跑": "v", "得": "u", "很": "d", "快": "a"}),
    Case("pos-dei-must", "pos", "你得马上去医院。",
         words=["得"], pos={"得": "v", "医院": "n"}, note="得 dei3 'must' is a modal verb"),
    Case("pos-liaojie", "pos", "我了解他的想法。",
         words=["了解"], pos={"了解": "v", "想法": "n"}),
    Case("pos-le", "pos", "我们吃了饭就走。",
         pos={"了": "u", "就": "d", "我们": "r"}),
    Case("pos-hui-can", "pos", "他会说三种语言。",
         words=[("三种", "三|种")], pos={"会": "v", "三种": "m", "语言": "n"}),
    Case("pos-chang-long", "pos", "这条河很长。",
         pos={"长": "a", "条": "m", "河": "n"}),
    Case("pos-zhang-grow", "pos", "孩子长得很快。",
         pos={"长": "v", "得": "u"}),
    Case("pos-measure", "pos", "我买了三本书。",
         pos={"三本": "m", "书": "n", "了": "u"}),
    Case("pos-ma", "pos", "你吃饭了吗？",
         pos={"吗": "u"}),
    Case("pos-yinwei-suoyi", "pos", "因为下雨，所以比赛取消了。",
         pos={"因为": "c", "所以": "c", "取消": "v"}),
    Case("pos-zai-prep", "pos", "我们在图书馆学习。",
         words=["在", "图书馆"], pos={"在": "p", "图书馆": "n", "学习": "v", "我们": "r"}),
    Case("pos-zai-verb", "pos", "他不在家。",
         words=["在"], pos={"在": "v", "不": "d"}, note="在 as the main verb 'be at'"),
    Case("pos-ba", "pos", "他把书放在桌子上。",
         pos={"把": "p", "书": "n", "桌子": "n"}),
    Case("pos-he-conj", "pos", "老师和学生都来了。",
         pos={"和": "c", "都": "d", "老师": "n"}),
    Case("pos-feichang", "pos", "他非常喜欢这本书。",
         pos={"非常": "d", "喜欢": "v"}),
    Case("pos-tai", "pos", "这件衣服太贵了。",
         pos={"太": "d", "贵": "a", "衣服": "n"}),
    Case("pos-dui-prep", "pos", "对这个问题，他有不同的看法。",
         words=["对"], pos={"对": "p", "问题": "n"}),
    Case("pos-dui-adj", "pos", "你说得对。",
         words=["对"], pos={"对": "a"}, note="对 'correct' is an adjective here"),
    Case("pos-yiqi-adv", "pos", "我们一起去吧。",
         words=["一起"], pos={"一起": "d", "吧": "u"}),
    Case("pos-yiqi-measure", "pos", "昨天发生了一起交通事故。",
         words=[("一起", "一|起")], pos={"一起": "m", "交通事故": "n"}),
    Case("pos-de-nominal", "pos", "这些花是红的。",
         pos={"这些": "r", "红": "a", "的": "u"}),

    # ------------------------------------------------------------------
    # Technical and medical vocabulary, the app's main reading material.
    Case("domain-mitochondria", "domain", "线粒体是细胞的能量工厂。",
         words=["线粒体", "细胞"], pos={"线粒体": "n"}),
    Case("domain-crc", "domain", "结直肠癌是常见的恶性肿瘤之一。",
         words=[("结直肠癌", "结直肠|癌", "结|直肠癌", "结|直肠|癌"), ("恶性肿瘤", "恶性|肿瘤")],
         pos={"恶性肿瘤": ("n", "a")}),
    Case("domain-hpylori", "domain", "幽门螺杆菌感染与胃癌密切相关。",
         words=[("幽门螺杆菌", "幽门|螺杆菌"), "胃癌", ("密切相关", "密切|相关")], not_words=["菌感"]),
    Case("domain-ihc", "domain", "免疫组织化学染色显示阳性。",
         words=[("免疫组织化学", "免疫|组织化学", "免疫组织|化学", "免疫|组织|化学"), "染色", "显示", "阳性"],
         not_words=["学染"]),
    Case("domain-cnn", "domain", "研究人员利用卷积神经网络进行图像分类。",
         words=[("卷积神经网络", "卷积|神经网络", "卷积|神经|网络"), "图像", "分类"],
         not_words=["积神", "经网"]),
    Case("domain-quantum", "domain", "量子纠缠是量子力学中的现象。",
         words=[("量子纠缠", "量子|纠缠"), ("量子力学", "量子|力学"), "现象"], not_words=["中的"]),
    Case("domain-amr", "domain", "抗生素耐药性日益严重。",
         words=["抗生素", ("耐药性", "耐药|性"), "日益"], not_words=["素耐"]),
    Case("domain-hemoglobin", "domain", "患者的血红蛋白浓度降低。",
         words=["患者", "血红蛋白", "浓度", "降低"]),
    Case("domain-dna", "domain", "脱氧核糖核酸由四种碱基组成。",
         words=[("脱氧核糖核酸", "脱氧|核糖核酸", "脱氧核糖|核酸"), "碱基", "组成"], not_words=["酸由"]),
    Case("domain-complexity", "domain", "该算法的时间复杂度为O(n log n)。",
         words=["算法", ("时间复杂度", "时间|复杂度")]),
    Case("domain-bayes", "domain", "后验概率与置信区间的计算。",
         words=[("后验概率", "后验|概率"), ("置信区间", "置信|区间"), "计算"], not_words=["验概", "信区"]),
    Case("domain-twosided", "domain", "双侧检验的P值小于0.05。",
         words=["双侧", "检验", "小于"]),
    Case("domain-neutrophil", "domain", "中性粒细胞计数升高。",
         words=[("中性粒细胞", "中性粒|细胞", "中性|粒细胞"), "计数", "升高"], not_words=["胞计"]),
    Case("domain-mitophagy", "domain", "线粒体自噬(mitophagy)在神经退行性疾病中起重要作用。",
         words=["线粒体", "自噬", ("神经退行性疾病", "神经|退行性|疾病", "神经退行性|疾病"), "重要", "作用"],
         not_words=["体自"]),
    Case("domain-rct", "domain", "本研究采用随机对照试验设计。",
         words=["采用", ("随机对照试验", "随机|对照|试验", "随机对照|试验")]),
    Case("domain-duiben", "domain", "我们对本研究的结果进行了分析。",
         words=["对", ("本研究", "本|研究")], not_words=["对本"]),
    Case("domain-zhongde", "domain", "线粒体在细胞中的作用。",
         words=["中", "的"], not_words=["中的"]),
    Case("domain-baogao", "domain", "每一研究报告多个效应量。",
         words=["报告", ("效应量", "效应|量")], not_words=["研究报告"],
         note="each study reports several effect sizes"),
    Case("domain-yigeren", "domain", "门口来了一个人。",
         words=[("一个", "一|个"), "人"], not_words=["一个人"]),
    Case("domain-biwei", "domain", "男女比例为三比二。",
         words=["比例", "为"], not_words=["例为"]),

    # ------------------------------------------------------------------
    # Names and words newer or rarer than most training data.
    # Amended after the first run: a transliterated full name joined by ·
    # is one word under the PKU standard, so that reading is accepted too.
    Case("names-einstein", "names", "阿尔伯特·爱因斯坦提出了相对论。",
         words=[("阿尔伯特·爱因斯坦", "阿尔伯特|·|爱因斯坦"), "提出", "相对论"],
         pos={"阿尔伯特·爱因斯坦": ("n", "o")}),
    Case("names-chinese", "names", "张伟和李娜下周去乌鲁木齐出差。",
         words=["张伟", "李娜", "和", "乌鲁木齐", "出差"], pos={"张伟": "n", "乌鲁木齐": "n"}),
    Case("names-ouyang", "names", "欧阳修是北宋著名的文学家。",
         words=["欧阳修", "北宋", "著名", ("文学家", "文学|家")]),
    Case("names-musk", "names", "特斯拉的马斯克宣布了新计划。",
         words=["特斯拉", "马斯克", "宣布"], not_words=["拉的"]),
    Case("names-covid", "names", "新冠病毒疫苗的有效性得到证实。",
         words=[("新冠病毒", "新冠|病毒"), "疫苗", ("有效性", "有效|性")]),
    Case("names-daihuo", "names", "网红直播带货成为新的消费模式。",
         words=["网红", "直播", "带货", ("消费模式", "消费|模式")]),

    # ------------------------------------------------------------------
    # Four-character idioms (underlined as one token).
    Case("idiom-huashe", "idiom", "他这样做简直是画蛇添足。",
         words=["画蛇添足"], pos={"画蛇添足": "i"}),
    Case("idiom-two", "idiom", "两国关系千丝万缕，一言难尽。",
         words=["千丝万缕", "一言难尽"], pos={"千丝万缕": "i", "一言难尽": "i"}),
    Case("idiom-shouzhu", "idiom", "守株待兔的做法不可取。",
         words=["守株待兔"], pos={"守株待兔": "i"}, not_words=["兔的"]),
    Case("idiom-yiju", "idiom", "这个计划可谓一举两得。",
         words=["一举两得"], pos={"一举两得": "i"}),
    Case("idiom-bantu", "idiom", "他半途而废，前功尽弃。",
         words=["半途而废", "前功尽弃"]),

    # ------------------------------------------------------------------
    # Numbers, mixed scripts, full-width forms, emoji, characters outside
    # the Basic Multilingual Plane.
    Case("mixed-quarter", "mixed", "2023年第三季度营收增长了12.5%。",
         words=[("第三季度", "第三|季度", "第|三|季度"), "营收", "增长"], pos={"了": "u"}),
    Case("mixed-bignumber", "mixed", "我们需要三百五十六个样本。",
         words=[("三百五十六个", "三百五十六|个"), "样本"], pos={"三百五十六个": "m"}),
    Case("mixed-iphone", "mixed", "他用iPhone拍了一张照片。",
         words=["用", "拍", ("一张", "一|张"), "照片"]),
    Case("mixed-fullwidth", "mixed", "ＡＢＣ公司成立于１９９９年。",
         words=["公司", "成立"]),
    Case("mixed-astral", "mixed", "𠮷野家的牛肉饭很好吃。",
         words=[("牛肉饭", "牛肉|饭"), "好吃"]),
    Case("mixed-emoji", "mixed", "今天天气很好😀，我们去公园吧！",
         words=["今天", "天气", "公园"], not_words=["今天天气"]),
    Case("mixed-crispr", "mixed", "CRISPR-Cas9技术可以精确编辑基因组。",
         words=["技术", "精确", "编辑", "基因组"]),
    Case("mixed-celsius", "mixed", "温度为37℃时酶活性最高。",
         words=["温度", ("酶活性", "酶|活性"), ("最高", "最|高")]),
    Case("mixed-spaces", "mixed", "恶性 肿瘤的 诊断\n需要 病理 检查。",
         words=["诊断", "病理", "检查"]),

    # ------------------------------------------------------------------
    # Traditional characters.
    Case("trad-nanjing", "traditional", "南京市長江大橋建成於1968年。",
         words=[("南京市", "南京|市"), ("長江大橋", "長江|大橋")], not_words=["市長"]),
    Case("trad-queshi", "traditional", "他說的確實在理。",
         words=["的", "確實"], not_words=["的確", "實在"]),
    Case("trad-mitochondria", "traditional", "粒線體是細胞的能量工廠。",
         words=["粒線體", "細胞"], pos={"粒線體": "n"}),
    Case("trad-programming", "traditional", "電腦程式設計需要邏輯思考能力。",
         words=["電腦", ("程式設計", "程式|設計"), "邏輯", "能力"]),
    Case("trad-heshang", "traditional", "已經結婚的和尚未結婚的都可以參加。",
         words=["和", "尚未"], not_words=["和尚"]),
    Case("trad-geren", "traditional", "這個人很聰明。",
         not_words=["個人"]),

    # ------------------------------------------------------------------
    # Classical and formal written Chinese.
    # Amended after the first run: the whole line is a quotation in the
    # idiom list, so one token for it is a correct reading too.
    Case("formal-lunyu", "formal", "学而时习之，不亦说乎？",
         words=[("学而时习之", "学|而|时|习|之", "学|而|时习|之", "学|而|时|习之")],
         not_words=["而时"]),
    Case("formal-fraction", "formal", "三分之一的患者出现了不良反应。",
         words=[("三分之一", "三|分之一"), ("不良反应", "不良|反应")], pos={"三分之一": "m"}, not_words=["一的"]),
    Case("formal-youciKejian", "formal", "由此可见，该方法优于传统方法。",
         words=[("由此可见", "由此|可见"), ("优于", "优|于"), "传统"]),
    Case("formal-zongshang", "formal", "综上所述，本文提出了一种新方法。",
         words=[("综上所述", "综上|所述"), "本文", "提出", ("一种", "一|种")]),

    # ------------------------------------------------------------------
    # Reduplication and separable verbs.
    Case("redup-xizao", "redup", "他洗了个澡就睡了。",
         words=["洗", "个", "澡"], not_words=["个澡"]),
    Case("redup-gaoxing", "redup", "大家高高兴兴地回家了。",
         words=[("高高兴兴", "高高|兴兴")], pos={"地": "u"}, not_words=["兴地"]),
    Case("redup-kankan", "redup", "你看看这本书。",
         words=[("看看", "看|看")]),
    Case("redup-bangmang", "redup", "我们帮了他一个大忙。",
         words=["帮", ("一个", "一|个"), ("大忙", "大|忙")]),
    Case("redup-shuibuzhao", "redup", "他睡不着觉。",
         words=[("睡不着", "睡|不|着", "睡|不着"), "觉"], not_words=["着觉"]),

    # ------------------------------------------------------------------
    # A paragraph longer than a transformer's 512-token window.
    Case("long-paragraph", "long", _LONG_PARAGRAPH,
         words=["结论", "强调", "线粒体", ("功能障碍", "功能|障碍"), "潜在", "作用"]),
]
