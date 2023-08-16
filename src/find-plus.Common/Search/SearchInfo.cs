using CommunityToolkit.Mvvm.ComponentModel;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Common.Search
{
	public class SearchInfo
	{
		
		/// <summary>
	 /// 关键字
	 /// </summary>

		public string Keywords { get; set; }

		/// <summary>
		/// 是否区分大小写
		/// </summary>
		public bool MatchCase { get; set; }

		/// <summary>
		/// 是否全字匹配
		/// </summary>

		public bool MatchWholeWord { get; set; }
	}
}
