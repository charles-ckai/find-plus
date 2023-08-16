using CommunityToolkit.Mvvm.ComponentModel;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Desktop.Models
{
	public partial class SearchInfoModel : ObservableObject
	{/// <summary>
	 /// 关键字
	 /// </summary>

		[ObservableProperty]
		public string keywords;

		/// <summary>
		/// 是否区分大小写
		/// </summary>
		[ObservableProperty]
		public bool matchCase;

		/// <summary>
		/// 是否全字匹配
		/// </summary>
		[ObservableProperty]
		public bool matchWholeWord;
	}
}
